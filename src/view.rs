//! 按席位生成海图、履历、手牌与私密舱室。公开航迹和后续可达海域均来自同一份规则海图。

use crate::{
    cards::{Nav, Role},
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
        let p = &self.crew[s];
        let hand = &p.hand;
        let cards: Vec<_> = hand
            .cards
            .iter()
            .enumerate()
            .map(|(i, c)| json!({"card_id":hand.ticket(i),"face":c.kind().name()}))
            .collect();
        let mut v = json!({"role":p.role.assignment(),"character":format!("你的人物是{}",p.job.name()),"hand":cards,"notes":p.notes});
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
        v.as_object_mut()
            .unwrap()
            .retain(|_, value| !value.is_null() && !value.as_array().is_some_and(|a| a.is_empty()));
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
        {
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
            [
                ("西", Nav::RedRum),
                ("北", Nav::Uprising),
                ("东", Nav::BlueRum),
            ]
            .into_iter()
            .map(|(label, nav)| {
                let dest = here.advance(self.long, nav);
                let mut route =
                    json!({"direction":label,"place":dest.name(self.long),"hex":[dest.x,dest.y]});
                if self.long && !here.supplied() && dest.supplied() {
                    route["supply"] = json!(true);
                }
                if let Some(role) = dest.port(self.long) {
                    route["port"] = json!(if role == Role::Leader {
                        "教团"
                    } else {
                        role.name()
                    });
                } else if let Some(site) = dest.site(self.long)
                    && self.living().len() > 1
                {
                    route["site_effect"] = json!(site.effect());
                }
                route
            })
            .collect()
        };
        let location = here.name(self.long);
        let mut v = json!({"summary":self.summary(),
            "alive_ids":self.living().into_iter().map(|s|self.id(s)).collect::<Vec<_>>(),"phase_label":self.phase_names().1,
            "voyage":if self.long{"long"}else{"short"},"location":location,
            "track":self.track.iter().map(|h|[h.x,h.y]).collect::<Vec<_>>(),"routes":routes,"crew":seats,
            "captain":self.id(self.captain),"mate":self.mate.map(|s|self.id(s)),"navigator":self.navigator.map(|s|self.id(s)),
            "draw_count":self.deck.len(),"discard_count":self.discard.len(),"logbook_count":self.logbook_len(),
            "threshold":self.threshold(),"last_ballot":self.last_vote,"last_card":self.sailed.map(|c|c.kind().name()),
            "rituals":self.revealed.iter().map(|r|r.name()).collect::<Vec<_>>(),"action_history":self.log,"dialogue_history":self.dialogue,
            "round_history":self.rounds});
        // 牌种是公开规则，只有具体手牌及交接票号属于持牌者。
        if self.round == 1 && self.stage == Stage::Mate {
            v["navigation_reference"] = json!(Nav::ALL.map(|nav| nav.name()));
        }
        if matches!(
            self.stage,
            Stage::FileCaptain | Stage::FileMate | Stage::Steer
        ) {
            v["navigation_rules"] = json!(Nav::ALL.map(|nav| json!({
                "face":nav.name(), "direction":nav.direction(), "effect":nav.effect()
            })));
        }
        if self.stage == Stage::Over {
            v["result"] = json!(self.victory());
        }
        v.as_object_mut().unwrap().retain(|key, value| {
            !value.is_null()
                && (key == "alive_ids" || !value.as_array().is_some_and(|a| a.is_empty()))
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
        // 控件与航线共享海图草稿，履历和发言记录另设只读面板。
        let panel = |id: &str| {
            item(StageComponent::NamedSandboxPanel {
                panel_id: id.into(),
            })
            .key(id)
            .height(auto())
        };
        let mut details = vec![panel("crew")];
        if !self.log.is_empty() {
            details.push(panel("logbook"));
        }
        if !self.dialogue.is_empty() {
            details.push(panel("dialogue"));
        }
        let mut ui = vec![layout(row([
            panel("map").width(fr(3)).min_width(680),
            row(details
                .into_iter()
                .map(|node| node.width(fr(1)).min_width(288)))
            .collapse(Collapse::Wrap)
            .gap(GapToken::Md)
            .key("ship_log")
            .width(fr(1))
            .min_width(288)
            .max_width(390),
        ]))];
        if mine.is_some() || privileged(v) {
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
