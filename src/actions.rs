//! 任命、密投、公开议事与倒航换任。密投先收齐再同时展示，平票依次排除候选。

use crate::{
    cards::{Card, Job, Ritual},
    state::{Board, Interrupt, Seat, Stage, private, public},
};
use alloc::{format, vec::Vec};
use plugin_sdk::{PluginRng, abi::*};
use serde_json::json;

impl Board {
    /// 航线在房间中确定，开局直接建立牌堆并分发私密身份。
    pub(crate) fn embark(
        &mut self,
        long: bool,
        rng: &mut impl PluginRng,
        events: &mut Vec<NewEvent>,
    ) {
        self.long = long;
        self.deck = Card::deck(self.long);
        rng.shuffle(&mut self.deck);
        self.rituals = Ritual::deck();
        rng.shuffle(&mut self.rituals);
        self.stage = Stage::Mate;
        self.tell(
            events,
            format!(
                "{}启航。{}抽中船长牌，担任首任船长。",
                if self.long {
                    "长途航线"
                } else {
                    "短途航线"
                },
                self.name(self.captain)
            ),
        );
        for (i, p) in self.crew.iter().enumerate() {
            events.push(private(
                        self.id(i),
                        "crew_dealt",
                        json!({"role":p.role.assignment(),"character":format!("你的人物是{}",p.job.name())}),
                    ));
        }
    }

    /// 调用方已按同一状态生成的动作目录完成严格校验。
    pub(crate) fn apply(
        &mut self,
        s: Seat,
        a: &GameAction,
        rng: &mut impl PluginRng,
        events: &mut Vec<NewEvent>,
    ) {
        let data = &a.payload;
        let target = || {
            self.seat(data["target_id"].as_str().unwrap_or(""))
                .expect("目标来自席位候选")
        };
        match a.action_type.as_str() {
            "wait" => self.passed.push(s),
            "appoint" => {
                let t = target();
                match self.stage {
                    Stage::Mate => {
                        self.mate = Some(t);
                        self.stage = if self.positions(false).is_empty() {
                            Stage::Rally
                        } else {
                            Stage::Navigator
                        };
                    }
                    Stage::Navigator => {
                        self.navigator = Some(t);
                        self.stage = Stage::Rally;
                    }
                    Stage::Emergency => {
                        self.navigator = Some(t);
                        self.stage = Stage::Prepare;
                    }
                    _ => unreachable!(),
                }
                self.tell(
                    events,
                    format!(
                        "{}受任为{}。",
                        self.name(t),
                        if self.mate == Some(t) {
                            "中尉"
                        } else {
                            "领航员"
                        }
                    ),
                );
            }
            "pay_debt" => {
                let t = target();
                self.transfer(s, t);
                self.interrupt = None;
            }
            "vacant_mate" => {
                self.mate = None;
                self.stage = Stage::Navigator;
            }
            "open_council" => {
                self.powers.councils.push(self.stage);
                self.stage = Stage::Discussion;
                self.completed.clear();
                self.powers.spoken.clear();
            }
            "pass_speech" => self.finish_speech(s),
            "speak" => {
                let content = data["content"].as_str().unwrap_or("").trim();
                self.powers.spoken.push(s);
                events.push(NewEvent {
                    actor_id: Some(self.id(s).into()),
                    event_type: "player_spoke".into(),
                    payload: json!({"content":content,"summary":content}),
                    visibility: VisibilityScope::Public,
                });
                self.dialogue.push(format!("{}：{}", self.name(s), content));
                self.record_speech(s, content);
                if self.dialogue.len() > 15 {
                    self.dialogue.remove(0);
                }
                if self.stage == Stage::Discussion {
                    self.finish_speech(s);
                }
            }
            "call_vote" => {
                self.stage = Stage::Vote;
                self.votes.fill(None);
                if self.voters().is_empty() {
                    self.reveal_ballot(events);
                }
            }
            "pledge" => {
                let n = data["guns"].as_u64().expect("已校验数量") as u8;
                self.votes[s] = Some(n);
                events.push(private(self.id(s), "pledge_sealed", json!({"guns":n})));
                if self.voters().iter().all(|&v| self.votes[v].is_some()) {
                    self.reveal_ballot(events);
                }
            }
            "tally" => self.tally(events),
            "strike" => {
                let loser = target();
                self.tell(
                    events,
                    format!("{}排除并列候选{}。", self.name(s), self.name(loser)),
                );
                self.tied.retain(|p| *p != loser);
                self.designated = loser;
                if self.tied.len() == 1 {
                    self.settle_mutiny(self.tied.first().copied(), events);
                }
            }
            "deal" => self.start_draw(rng, events),
            "file" | "steer" => {
                let index = (0..self.crew[s].hand.cards.len())
                    .find(|i| self.crew[s].hand.ticket(*i) == data["card_id"])
                    .expect("已校验手牌");
                self.play_navigation(s, index, rng, events);
            }
            "jump" => self.deny(s, events),
            "redraw" => {
                self.powers.redraw = None;
                self.discard.append(&mut self.crew[s].hand.cards);
                let cards = self.draw_cards(2, rng);
                self.hand_to(s, cards, events);
            }
            "choose_crew" => {
                let t = target();
                self.choose_crew(t, rng, events);
            }
            "reveal_rite" => self.begin_rite(events),
            "allocate" => {
                self.gifts = ["first", "second", "third"]
                    .iter()
                    .filter_map(|k| data[*k].as_str().and_then(|id| self.seat(id)))
                    .collect();
                self.answer_rite(s, events);
            }
            "convert" => {
                self.gifts = alloc::vec![target()];
                self.answer_rite(s, events);
            }
            "close_eyes" => self.answer_rite(s, events),
            "activate" => self.activate(s, rng, events),
            "skill_target" => {
                let t = target();
                self.skill_pick(t, rng, events);
            }
            "keep_top" | "discard_top" => {
                if a.action_type == "discard_top"
                    && let Some(c) = self.deck.pop()
                {
                    self.discard.push(c);
                }
                if self.interrupt.is_some() {
                    self.interrupt = None;
                } else {
                    self.end_navigation(self.captain);
                }
            }
            "add_all" | "decline_all" => {
                let Some(Interrupt::AddAll { owner, target }) = self.interrupt.take() else {
                    unreachable!()
                };
                if a.action_type == "add_all" {
                    self.powers.excluded.retain(|p| *p != target);
                    let n = core::mem::take(&mut self.crew[target].guns);
                    *self.votes[target].get_or_insert(0) += n;
                    self.last_vote.clone_from(&self.votes);
                } else {
                    self.powers.reset_instigator = Some(owner);
                }
            }
            _ => unreachable!("只执行动作目录内的动作"),
        }
        if matches!(self.stage, Stage::Count | Stage::Tie) {
            self.record_ballot(false, None);
        }
    }
    fn finish_speech(&mut self, s: Seat) {
        self.completed.push(s);
        if self.completed.len() == self.living().len() {
            self.stage = *self.powers.councils.last().expect("议事有返回阶段");
            self.completed.clear();
        }
    }
    fn reveal_ballot(&mut self, events: &mut Vec<NewEvent>) {
        self.stage = Stage::Count;
        for (p, v) in self.crew.iter_mut().zip(&self.votes) {
            p.guns -= v.unwrap_or(0);
        }
        self.last_vote.clone_from(&self.votes);
        events.push(public(
            "pledges_revealed",
            json!({"guns":self.votes,"summary":"全员同时亮筹"}),
        ));
    }
    fn tally(&mut self, events: &mut Vec<NewEvent>) {
        if self.vote_total() < u16::from(self.threshold()) {
            self.settle_mutiny(None, events);
            return;
        }
        let candidates: Vec<_> = self
            .voters()
            .into_iter()
            .filter(|&s| !self.crew[s].mute)
            .collect();
        let Some(best) = candidates.iter().map(|&s| self.vote_points(s)).max() else {
            self.settle_mutiny(None, events);
            return;
        };
        self.tied = candidates
            .into_iter()
            .filter(|&s| self.vote_points(s) == best)
            .collect();
        if self.tied.len() == 1 {
            self.settle_mutiny(self.tied.first().copied(), events);
        } else {
            self.stage = Stage::Tie;
            self.designated = self.captain;
            self.tell(
                events,
                "哗变票数并列，由原船长先排除一人，再由被排除者接力。".into(),
            );
        }
    }
    fn settle_mutiny(&mut self, winner: Option<Seat>, events: &mut Vec<NewEvent>) {
        self.record_ballot(true, winner);
        for (s, v) in self.votes.iter_mut().enumerate() {
            let paid = v.take().unwrap_or(0);
            let refund = if winner.is_none() || self.powers.refund == Some(s) && winner != Some(s) {
                paid
            } else if self.crew[s].shown && self.crew[s].job == Job::Gunsmith {
                paid.min(1)
            } else {
                0
            };
            self.crew[s].guns += refund;
        }
        if let Some(s) = self.powers.reset_instigator.take() {
            self.crew[s].shown = false;
        }
        if let Some(new) = winner {
            self.tell(events, format!("哗变成功，{}接任船长。", self.name(new)));
            self.next_round(new);
        } else {
            self.tell(
                events,
                "哗变未成，退还展示的枪筹，原导航队准备出航。".into(),
            );
            self.stage = Stage::Prepare;
        }
    }
}
