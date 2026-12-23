//! 合法动作目录。点选、模型 Schema、权威校验与超时出招共用本席可见的候选项。

use crate::{
    cards::Ritual,
    state::{Board, Interrupt, Seat, Stage},
};
use alloc::{format, string::String, vec, vec::Vec};
use plugin_sdk::abi::*;
use serde_json::{Value, json};

pub(crate) struct Field {
    pub(crate) key: &'static str,
    pub(crate) title: &'static str,
    pub(crate) values: Vec<(Value, String)>,
}
pub(crate) struct Offer {
    pub(crate) kind: &'static str,
    pub(crate) label: String,
    pub(crate) fields: Vec<Field>,
}
impl Offer {
    fn simple(kind: &'static str, label: &str) -> Self {
        Self {
            kind,
            label: label.into(),
            fields: vec![],
        }
    }
    fn one(
        kind: &'static str,
        label: &str,
        key: &'static str,
        title: &'static str,
        values: Vec<(Value, String)>,
    ) -> Self {
        Self {
            kind,
            label: label.into(),
            fields: vec![Field { key, title, values }],
        }
    }
    pub(crate) fn allowed(&self) -> AllowedAction {
        let mut props = json!({});
        for f in &self.fields {
            props[f.key] = if f.key == "content" {
                json!({"type":"string","title":f.title,"minLength":1,"maxLength":320})
            } else {
                let value_type = if f.values.first().is_some_and(|(v, _)| v.is_number()) {
                    "integer"
                } else {
                    "string"
                };
                let one_of: Vec<Value> = f
                    .values
                    .iter()
                    .map(|(v, label)| json!({"const": v, "title": label}))
                    .collect();
                json!({"type":value_type,"oneOf":one_of,"title":f.title})
            };
        }
        let mut payload_schema = json!({"type":"object","properties":props,"required":self.fields.iter().map(|f|f.key).collect::<Vec<_>>(),"additionalProperties":false});
        if self.kind == "speak" {
            payload_schema["x-channel"] = json!("turn");
        }
        AllowedAction {
            action_type: self.kind.into(),
            label: self.label.clone(),
            payload_schema,
        }
    }
    fn accepts(&self, action: &GameAction) -> bool {
        let Some(obj) = action.payload.as_object() else {
            return false;
        };
        self.kind == action.action_type
            && obj.len() == self.fields.len()
            && self.fields.iter().all(|f| {
                obj.get(f.key).is_some_and(|v| {
                    if f.key == "content" {
                        v.as_str()
                            .is_some_and(|t| !t.trim().is_empty() && t.chars().count() <= 320)
                    } else {
                        f.values.iter().any(|(candidate, _)| candidate == v)
                    }
                })
            })
    }
    fn first(&self) -> Option<GameAction> {
        let mut payload = json!({});
        for f in &self.fields {
            payload[f.key] = f.values.first()?.0.clone();
        }
        Some(GameAction {
            action_type: self.kind.into(),
            payload,
            client_req_id: None,
            expected_phase_seq: None,
        })
    }
}
impl Board {
    fn seat_option(&self, s: Seat) -> (Value, String) {
        let seat = &self.seats[s];
        (
            json!(seat.actor_id),
            format!("{}号 {}", seat.seat_no, seat.display_name),
        )
    }
    fn seat_offer(&self, kind: &'static str, label: &str, targets: Vec<Seat>) -> Offer {
        Offer::one(
            kind,
            label,
            "target_id",
            "目标船员",
            targets.into_iter().map(|s| self.seat_option(s)).collect(),
        )
    }
    fn core_offers(&self, s: Seat) -> Vec<Offer> {
        let plain = |k, l| vec![Offer::simple(k, l)];
        if let Some(ask) = &self.interrupt {
            if ask.actor() != s {
                return vec![];
            }
            return match ask {
                Interrupt::Targets { job, picks, .. } => vec![self.seat_offer(
                    "skill_target",
                    self.skill_prompt(*job, picks.len()),
                    self.skill_targets(s, *job, picks),
                )],
                Interrupt::Debt { payer } => vec![
                    self.seat_offer(
                        "pay_debt",
                        "选择收取最后一枚枪筹的队员",
                        self.field_team()
                            .into_iter()
                            .filter(|p| p != payer)
                            .collect(),
                    ),
                ],
                Interrupt::Look { .. } => vec![
                    Offer::simple("keep_top", "放回牌库顶"),
                    Offer::simple("discard_top", "暗弃这张牌"),
                ],
                Interrupt::AddAll { .. } => vec![
                    Offer::simple("decline_all", "维持原数"),
                    Offer::simple("add_all", "投入全部枪筹"),
                ],
            };
        }
        if self.actor().is_some_and(|actor| actor != s) {
            return vec![];
        }
        match self.stage {
            Stage::Mate | Stage::Navigator | Stage::Emergency => {
                let emergency = self.stage == Stage::Emergency;
                let label = match self.stage {
                    Stage::Mate => "任命中尉",
                    Stage::Emergency => "任命紧急领航员",
                    _ => "任命领航员",
                };
                let mut offers = vec![self.seat_offer("appoint", label, self.positions(emergency))];
                if self.stage == Stage::Mate && self.living().len() == 2 {
                    offers.push(Offer::simple("vacant_mate", "中尉由随机牌代行"));
                }
                offers
            }
            Stage::Rally => plain("call_vote", "开始同时密投"),
            Stage::Discussion => {
                if !self.completed.contains(&s) {
                    plain("pass_speech", "结束发言")
                } else {
                    vec![]
                }
            }
            Stage::Vote => {
                if self.votes[s].is_some() || !self.voters().contains(&s) {
                    return vec![];
                }
                let max = if self.powers.limited {
                    self.crew[s].guns.min(1)
                } else {
                    self.crew[s].guns
                };
                let min = u8::from(self.powers.forced.contains(&s) && max > 0);
                vec![Offer::one(
                    "pledge",
                    "秘密投入枪筹",
                    "guns",
                    "展示数量",
                    (min..=max).map(|n| (json!(n), format!("{n} 枚"))).collect(),
                )]
            }
            Stage::Count => plain("tally", "结算已展示的枪筹"),
            Stage::Tie => vec![self.seat_offer("strike", "排除一名并列者", self.tied.clone())],
            Stage::Prepare => plain("deal", "分发导航牌"),
            Stage::FileCaptain | Stage::FileMate | Stage::Steer => {
                let steer = self.stage == Stage::Steer;
                let hand = &self.crew[s].hand;
                let mut opts = vec![Offer::one(
                    if steer { "steer" } else { "file" },
                    if steer {
                        "选择最终航向"
                    } else {
                        "密封入日志"
                    },
                    "card_id",
                    "导航牌",
                    (0..hand.cards.len())
                        .map(|i| (json!(hand.ticket(i)), hand.cards[i].kind().name().into()))
                        .collect(),
                )];
                if steer {
                    opts.push(Offer::simple("jump", "拒令并跳船"));
                } else if self.powers.redraw == Some(s) {
                    opts.push(Offer::simple("redraw", "档案员 · 换抽两张"));
                }
                opts
            }
            Stage::Map | Stage::Recipient => {
                let label = if self.stage == Stage::Map {
                    self.site().map_or("选择船员", |v| v.name())
                } else {
                    "指定观察者"
                };
                vec![self.seat_offer(
                    "choose_crew",
                    label,
                    self.living().into_iter().filter(|&i| i != s).collect(),
                )]
            }
            Stage::Spyglass => vec![
                Offer::simple("keep_top", "放回牌库顶"),
                Offer::simple("discard_top", "暗弃这张牌"),
            ],
            Stage::Uprising => plain("reveal_rite", "翻开仪式牌"),
            Stage::Rite => {
                if self.completed.contains(&s) {
                    return vec![];
                }
                if s == self.leader() {
                    match self.revealed.last() {
                        Some(Ritual::Conversion) if !self.convertible().is_empty() => {
                            return vec![self.seat_offer(
                                "convert",
                                "秘密选择皈依者",
                                self.convertible(),
                            )];
                        }
                        Some(Ritual::Stash) => {
                            let targets: Vec<_> = self
                                .living()
                                .into_iter()
                                .map(|i| self.seat_option(i))
                                .collect();
                            let fields = [
                                ("first", "第一枚"),
                                ("second", "第二枚"),
                                ("third", "第三枚"),
                            ]
                            .into_iter()
                            .take(usize::from(self.supply().min(3)))
                            .map(|(key, title)| Field {
                                key,
                                title,
                                values: targets.clone(),
                            })
                            .collect();
                            return vec![Offer {
                                kind: "allocate",
                                label: "秘密分配教团军需".into(),
                                fields,
                            }];
                        }
                        _ => {}
                    }
                }
                plain("close_eyes", "完成闭眼仪式")
            }
            Stage::Over => vec![],
        }
    }
    pub(crate) fn offers(&self, s: Seat) -> Vec<Offer> {
        if !self.crew[s].alive {
            return vec![];
        }
        let mut offers = self.core_offers(s);
        let optional = offers.is_empty();
        if optional && self.passed.contains(&s) {
            return vec![];
        }
        if !optional
            && self.open_window()
            && matches!(
                self.stage,
                Stage::Mate | Stage::Rally | Stage::Map | Stage::Recipient
            )
            && !self.powers.councils.contains(&self.stage)
        {
            offers.push(Offer::simple("open_council", "邀请全员议事"));
        }
        if self.can_activate(s) {
            offers.push(Offer::simple(
                "activate",
                &format!("发动{}", self.crew[s].job.name()),
            ));
        }
        if !optional
            && self.open_window()
            && matches!(
                self.stage,
                Stage::Mate | Stage::Rally | Stage::Discussion | Stage::Map | Stage::Recipient
            )
            && !self.crew[s].mute
            && !self.powers.spoken.contains(&s)
            && !(self.stage == Stage::Discussion && self.completed.contains(&s))
        {
            offers.push(Offer::one(
                "speak",
                "公开发言",
                "content",
                "发言正文",
                vec![],
            ));
        }
        if optional && !offers.is_empty() {
            offers.insert(0, Offer::simple("wait", "本轮仅在自己行动时介入"));
        }
        offers
    }
    pub(crate) fn validate(&self, id: &str, action: &GameAction) -> Result<Seat, AbiError> {
        let s = self
            .seat(id)
            .ok_or_else(|| AbiError::new("not_seated", "该席位未参战"))?;
        if !self.offers(s).iter().any(|o| o.accepts(action)) {
            return Err(AbiError::new(
                "illegal_move",
                "请按当前阶段和本席候选提交，检查目标、数量及手牌是否仍然有效",
            ));
        }
        Ok(s)
    }
    pub(crate) fn fallback(&self, id: &str) -> Option<GameAction> {
        let s = self.seat(id)?;
        if !self.crew[s].alive {
            return None;
        }
        self.offers(s).first()?.first()
    }
    pub(crate) fn voters(&self) -> Vec<Seat> {
        self.living()
            .into_iter()
            .filter(|&p| p != self.captain && !self.powers.excluded.contains(&p))
            .collect()
    }
    pub(crate) fn convertible(&self) -> Vec<Seat> {
        self.living()
            .into_iter()
            .filter(|&p| p != self.leader() && !self.crew[p].examined && !self.crew[p].met_leader)
            .collect()
    }
    pub(crate) fn threshold(&self) -> u8 {
        let base: u8 = if self.powers.limited {
            1
        } else {
            match self.seats.len() {
                5..=7 => 3,
                8 | 9 => 4,
                _ => 5,
            }
        };
        if self.powers.half {
            base.div_ceil(2)
        } else {
            base
        }
    }
}
