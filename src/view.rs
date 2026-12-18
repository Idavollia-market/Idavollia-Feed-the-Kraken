//! 按席位生成海图、履历、手牌与私密舱室。公开航迹和后续可达海域均来自同一份规则海图。

use crate::{
    cards::{Job, Nav, Role},
    offers::Offer,
    state::{Board, Interrupt, Seat, Stage},
};
use alloc::{format, string::String, vec, vec::Vec};
use plugin_sdk::abi::*;
use serde_json::{Value, json};

impl Board {
    fn mine(&self, v: &ViewerContext) -> Option<Seat> {
        if v.access == ViewerAccess::Player {
            self.seat(&v.viewer_id)
        } else {
            None
        }
    }
    pub(crate) fn summary(&self) -> String {
        let name = self.actor().map(|s| self.name(s)).unwrap_or("全体船员");
        if self.interrupt.is_some() {
            return format!("{name}正在结算已翻开的人物能力。");
        }
        let what = match self.stage {
            Stage::Setup => "选择海图",
            Stage::Mate => "任命中尉",
            Stage::Navigator => "任命领航员",
            Stage::Rally => "听取意见后发起忠诚质询",
            Stage::Discussion => "议事，可发言或过麦",
            Stage::Vote => "秘密决定展示几枚枪筹",
            Stage::Count => "结算本次哗变，亮筹后的人物牌可发动",
            Stage::Tie => "排除一名并列候选",
            Stage::Prepare => "准备分发导航牌，抽牌前的人物牌可发动",
            Stage::FileCaptain | Stage::FileMate => "从手牌中选一张密封入日志",
            Stage::Steer => "决定航向，或拒令跳船",
            Stage::Emergency => "重新任命紧急领航员",
            Stage::Map => self.site().map_or("选择船员", |v| v.name()),
            Stage::Recipient => "指定一名观察者",
            Stage::Spyglass => "决定是否保留牌库顶",
            Stage::Uprising => "翻开仪式牌，巫师可在此时发动",
            Stage::Rite => "进行闭眼仪式",
            Stage::Over => return self.victory().unwrap().summary,
        };
        format!("{name} · {what}")
    }
    fn private_data(&self, s: Seat) -> Value {
        if self.stage == Stage::Setup {
            return json!({});
        }
        let p = &self.crew[s];
        let hand = &p.hand;
        let cards:Vec<_>=hand.cards.iter().enumerate().map(|(i,c)|json!({"card_id":hand.ticket(i),"face":c.kind().name()})).collect();
        let mut v = json!({"role":p.role.name(),"character":p.job.name(),"hand":cards,"notes":p.notes});
        if p.original == Role::Pirate {
            v["original_pirates"] = json!(
                self.crew
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.original == Role::Pirate)
                    .map(|(i, _)| self.id(i))
                    .collect::<Vec<_>>()
            );
        }
        if self.ballot_hidden() {
            v["guns"] = json!(p.guns);
            v["pledge"] = json!(self.votes[s]);
        }
        if p.met_leader {
            v["leader"] = json!(self.id(self.leader()));
        }
        if self.stage == Stage::Spyglass && self.designated == s
            || matches!(self.interrupt,Some(Interrupt::Look{owner}) if owner==s)
        {
            v["top"] = json!(self.deck.last().map(|c| c.kind().name()));
        }
        v.as_object_mut().unwrap().retain(|_, value| {
            !value.is_null() && !value.as_array().is_some_and(|a| a.is_empty())
        });
        v
    }
    fn safe_private(&self, v: &ViewerContext) -> Value {
        if let Some(s) = self.mine(v) {
            return self.private_data(s);
        }
        if privileged(v) {
            return json!({"cabins":self.seats.iter().enumerate().map(|(i,_)|json!({"seat":self.id(i),"cabin":self.private_data(i)})).collect::<Vec<_>>()});
        }
        json!({})
    }
    fn badges(&self, s: Seat) -> Vec<TableBadge> {
        let p = &self.crew[s];
        let mut b = vec![];
        if self.stage != Stage::Setup {
            for (yes, name) in [
                (s == self.captain, "船长"),
                (self.mate == Some(s), "中尉"),
                (self.navigator == Some(s), "领航员"),
                (p.rest, "歇班"),
                (p.examined, "免疫皈依"),
                (p.mute, "禁言"),
                (!p.alive, "已离船"),
            ] {
                if yes {
                    b.push(TableBadge {
                        label: name.into(),
                        tone: if !p.alive || name == "禁言" {
                            BadgeTone::Danger
                        } else {
                            BadgeTone::Accent
                        },
                    });
                }
            }
        }
        b
    }
    fn public_data(&self) -> Value {
        let here = self.position();
        let setup = self.stage == Stage::Setup;
        let seats:Vec<_>=self.crew.iter().enumerate().map(|(s,p)|{
            let badge:Vec<_>=self.badges(s).into_iter().map(|b|b.label).collect();
            let mut data = json!({"id":self.id(s),"badges":badge,"guns":if self.ballot_hidden(){None}else{Some(p.guns)},
                "resume":p.resume.iter().map(|c|c.kind().name()).collect::<Vec<_>>(),
                "excluded_factions":p.exclusions.iter().map(|r|if *r==Role::Leader{"教团"}else{r.name()}).collect::<Vec<_>>(),
                "character":p.known_job.then(||p.job.name()),"used":p.shown,"aboard":p.alive,
                "role":(self.stage==Stage::Over).then(||p.role.name())});
            data.as_object_mut().unwrap().retain(|key, value| {
                !value.is_null()
                && !(matches!(key.as_str(), "badges" | "resume" | "excluded_factions") && value.as_array().is_some_and(|a| a.is_empty()))
                && !(matches!(key.as_str(), "used") && value == false)
            });
            data
        }).collect();
        let routes: Vec<_> = if self.stage == Stage::Over {
            vec![]
        } else {
            [("西",Nav::RedRum),("北",Nav::Uprising),("东",Nav::BlueRum)].into_iter().map(|(label,nav)|{
            let dest=here.advance(self.long,nav);json!({"direction":label,"place":dest.name(self.long),"hex":[dest.x,dest.y]})
        }).collect()
        };
        let location = here.name(self.long);
        let mut v = json!({"summary":self.summary(),
            "alive_ids":self.living().into_iter().map(|s|self.id(s)).collect::<Vec<_>>(),"phase_label":self.phase_names().1,
            "voyage":if self.long{"long"}else{"short"},"location":location,
            "track":self.track.iter().map(|h|[h.x,h.y]).collect::<Vec<_>>(),"routes":routes,"crew":seats,
            "captain":(!setup).then(||self.id(self.captain)),"mate":self.mate.map(|s|self.id(s)),"navigator":self.navigator.map(|s|self.id(s)),
            "draw_count":self.deck.len(),"discard_count":self.discard.len(),"logbook_count":self.logbook_len(),
            "threshold":self.threshold(),"last_ballot":self.last_vote,"last_card":self.sailed.map(|c|c.kind().name()),
            "rituals":self.revealed.iter().map(|r|r.name()).collect::<Vec<_>>(),"action_history":self.log,"dialogue_history":self.dialogue});
        if setup {
            v["reference"] = json!({"factions":Role::ALL.map(|r|r.name()),"navigation":Nav::ALL.map(|c|c.name()),
            "characters":Job::ALL.map(|j|j.name())});
        }
        if self.stage == Stage::Over {
            v["result"] = json!(self.victory());
        }
        v.as_object_mut().unwrap().retain(|key, value| {
            !value.is_null() && (key == "alive_ids" || !value.as_array().is_some_and(|a| a.is_empty()))
        });
        v
    }
    fn logbook_len(&self) -> usize {
        if self.stage == Stage::Steer {
            2
        } else {
            self.logbook.len()
        }
    }
    pub(crate) fn project(&self, v: &ViewerContext) -> ProjectedView {
        let mine = self.mine(v);
        let offers = mine.map(|s| self.offers(s)).unwrap_or_default();
        let allowed = offers.iter().map(Offer::allowed).collect();
        let mut ui = vec![UiDirective::NamedSandboxPanel {
            panel_id: "map".into(),
        }];
        let mut stations = Vec::new();
        if self.stage != Stage::Setup {
            stations.push(UiDirective::NamedSandboxPanel {
                panel_id: "logbook".into(),
            });
        }
        stations.push(self.table(mine, &offers));
        if !offers.is_empty() {
            stations.push(UiDirective::ActionBar);
        }
        ui.push(UiDirective::Row { children: stations });
        for o in &offers {
            if o.fields.len() == 1 && o.fields[0].key == "target_id" {
                ui.push(UiDirective::TargetSelector {
                    action_type: o.kind.into(),
                    target_ids: o.fields[0]
                        .values
                        .iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect(),
                    min_targets: 1,
                    max_targets: 1,
                    confirm: true,
                });
            }
        }
        if self.stage != Stage::Setup && (mine.is_some() || privileged(v)) {
            let seats = mine
                .map(|s| vec![s])
                .unwrap_or_else(|| (0..self.crew.len()).collect());
            let mut entries = vec![];
            for s in seats {
                let p = &self.crew[s];
                entries.push(secret(
                    format!("{} · 阵营", self.name(s)),
                    p.role.name().into(),
                    Some(p.role.asset().into()),
                ));
                entries.push(secret(
                    p.job.name().into(),
                    p.job.rule().into(),
                    Some(p.job.asset()),
                ));
                if p.original == Role::Pirate {
                    let others = self
                        .crew
                        .iter()
                        .enumerate()
                        .filter(|(_, p)| p.original == Role::Pirate)
                        .map(|(i, _)| self.name(i))
                        .collect::<Vec<_>>()
                        .join("、");
                    entries.push(secret("启航时的海盗密会".into(), others, None));
                }
                for note in &p.notes {
                    entries.push(secret("航海密记".into(), note.clone(), None));
                }
            }
            ui.push(UiDirective::SecretDrawer {
                entries,
                press_to_reveal: mine.is_some(),
            });
        }
        let phase = self.phase();
        ProjectedView {
            room_id: self.room_id.clone(),
            viewer_id: v.viewer_id.clone(),
            phase: phase.name,
            phase_seq: 0,
            round_num: self.round,
            floor_mode: phase.floor_mode,
            active_speaker_id: phase.active_speaker_id,
            players: self.seats.clone(),
            public_state: self.public_data(),
            private_state: self.safe_private(v),
            allowed_actions: allowed,
            ui_directives: ui,
        }
    }
    fn table(&self, mine: Option<Seat>, offers: &[Offer]) -> UiDirective {
        let seats = self
            .crew
            .iter()
            .enumerate()
            .map(|(s, p)| {
                let shown = p
                    .resume
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        let mut card = face(c.kind().asset(), c.kind().name());
                        card.instance_id = Some(format!("resume:{s}:{i}"));
                        card
                    })
                    .collect();
                TableSeat {
                    actor_id: self.id(s).into(),
                    status: if self.ballot_hidden() {
                        self.last_vote
                            .get(s)
                            .copied()
                            .flatten()
                            .filter(|_| self.stage != Stage::Vote)
                            .map_or_else(|| "密投中".into(), |n| format!("亮筹 {n}"))
                    } else {
                        format!("枪筹 {} · 履历 {}", p.guns, p.resume.len())
                    },
                    badges: self.badges(s),
                    dimmed: !p.alive,
                    concealed: 0,
                    back_asset: None,
                    token_asset: None,
                    shown,
                    tokens: None,
                }
            })
            .collect();
        let map = if self.long { "long" } else { "short" };
        let mut zones = vec![];
        if self.stage != Stage::Setup {
            let mut chart = face(map, &self.position().name(self.long));
            chart.detail = Some(self.route_text());
            chart.instance_id = Some("sea_chart".into());
            zones.push(zone("chart", TableSlot::Reference, "航海图", vec![chart]));
            let mut log = face("back", "航海日志");
            log.face_down = true;
            let mut pile = zone("logbook", TableSlot::Pile, "航海日志", vec![log]);
            pile.count = Some(self.logbook_len() as u32);
            zones.push(pile);
            if let Some(c) = self.sailed {
                let mut card = face(c.kind().asset(), c.kind().name());
                card.instance_id = Some("last_course".into());
                zones.push(zone("course", TableSlot::Center, "最近航向", vec![card]));
            }
        }
        if let Some(s) = mine {
            let h = &self.crew[s].hand;
            if !h.cards.is_empty() {
                let cards = h
                    .cards
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        let mut card = face(c.kind().asset(), c.kind().name());
                        let id = h.ticket(i);
                        card.detail = Some(c.kind().effect().into());
                        card.instance_id = Some(id.clone());
                        if let Some(o) = offers.iter().find(|o| matches!(o.kind, "file" | "steer"))
                        {
                            card.pick = Some(pick(o.kind, "card_id", json!(id)));
                        }
                        card
                    })
                    .collect();
                zones.push(zone("hand", TableSlot::Hand, "本席导航牌", cards));
            }
            for o in offers
                .iter()
                .filter(|o| matches!(o.kind, "choose_voyage" | "pledge"))
            {
                let f = &o.fields[0];
                let cards = f
                    .values
                    .iter()
                    .map(|v| {
                        let (asset, label) = match v.as_str() {
                            Some("short") => ("voyage_short", "短途航线".into()),
                            Some("long") => ("voyage_long", "长途航线".into()),
                            _ => ("gun", format!("{} 枚", v)),
                        };
                        let mut c = face(asset, &label);
                        c.pick = Some(pick(o.kind, f.key, v.clone()));
                        c
                    })
                    .collect();
                zones.push(zone("choices", TableSlot::Choices, &o.label, cards));
            }
        }
        UiDirective::TableScene {
            center_note: (self.stage != Stage::Setup).then(|| {
                format!(
                    "船位：{}　{}",
                    self.position().name(self.long),
                    self.route_text()
                )
            }),
            seats,
            zones,
        }
    }
    fn route_text(&self) -> String {
        if self.stage == Stage::Over {
            return self.ending.clone();
        }
        [
            ("西", Nav::RedRum),
            ("北", Nav::Uprising),
            ("东", Nav::BlueRum),
        ]
        .into_iter()
        .map(|(s, c)| {
            format!(
                "{s} → {}",
                self.position().advance(self.long, c).name(self.long)
            )
        })
        .collect::<Vec<_>>()
        .join(" / ")
    }
}
fn privileged(v: &ViewerContext) -> bool {
    matches!(
        v.access,
        ViewerAccess::GameMaster
            | ViewerAccess::AuthorizedSpectator
            | ViewerAccess::AuthorizedReplay
    )
}
fn secret(label: String, content: String, asset_id: Option<String>) -> SecretEntry {
    SecretEntry {
        label,
        content,
        asset_id,
    }
}
fn pick(kind: &str, field: &str, value: Value) -> TablePick {
    TablePick {
        action_type: kind.into(),
        field: field.into(),
        value,
        requires: vec![],
        target_ids: vec![],
        primary: true,
        await_drop: None,
        hint: None,
        confirm: Some(true),
    }
}
fn face(asset: &str, label: &str) -> TableCard {
    TableCard {
        instance_id: None,
        asset_id: asset.into(),
        alt: label.into(),
        caption: Some(label.into()),
        detail: None,
        detail_placement: None,
        face_down: false,
        pick: None,
    }
}
fn zone(id: &str, slot: TableSlot, label: &str, cards: Vec<TableCard>) -> TableZone {
    TableZone {
        id: id.into(),
        slot,
        label: label.into(),
        when_field: None,
        count: None,
        order_field: None,
        cards,
        drops: None,
        tokens: None,
    }
}
