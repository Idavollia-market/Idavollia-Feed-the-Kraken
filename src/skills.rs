//! 中文人物牌。翻牌时登记持有者并暂停主流程，目标与后续选择均经席位权限验证。

use crate::{
    cards::Job,
    state::{Board, Interrupt, Seat, Stage},
};
use alloc::{format, vec, vec::Vec};
use plugin_sdk::{PluginRng, abi::NewEvent};

impl Board {
    fn pick_count(job: Job) -> usize {
        match job {
            Job::Agitator | Job::Minstrel | Job::Apothecary => 2,
            Job::Witch => 3,
            Job::Mentor
            | Job::Collector
            | Job::Archivist
            | Job::Smuggler
            | Job::Peacemaker
            | Job::Instigator
            | Job::Troublemaker
            | Job::Thief => 1,
            _ => 0,
        }
    }
    pub(crate) fn skill_prompt(&self, job: Job, n: usize) -> &'static str {
        match (job, n) {
            (Job::Apothecary, 0) => "取下谁的歇班牌？",
            (Job::Apothecary, _) => "将歇班牌交给谁？",
            (Job::Witch, 0) => "选择第一位出资者",
            (Job::Witch, 1) => "选择第二位出资者",
            (Job::Witch, _) => "选择收取枪筹的船员",
            (Job::Minstrel | Job::Agitator, 0) => "选择第一名船员",
            (Job::Minstrel | Job::Agitator, _) => "选择第二名船员",
            (Job::Mentor, _) => "让谁的人物牌恢复可用？",
            (Job::Collector, _) => "选择付款的导航队成员",
            (Job::Archivist | Job::Smuggler, _) => "选择获益的船长或中尉",
            _ => "选择人物能力的目标",
        }
    }
    pub(crate) fn skill_targets(&self, owner: Seat, job: Job, picks: &[Seat]) -> Vec<Seat> {
        self.living()
            .into_iter()
            .filter(|&s| match job {
                Job::Mentor => s != owner && self.crew[s].shown,
                Job::Thief => s != owner && self.crew[s].guns > 0,
                Job::Minstrel | Job::Agitator => !picks.contains(&s),
                Job::Apothecary => {
                    if picks.is_empty() {
                        self.crew[s].rest
                    } else {
                        !self.crew[s].rest
                    }
                }
                Job::Collector => self.field_team().contains(&s),
                Job::Smuggler | Job::Archivist => s == self.captain || Some(s) == self.mate,
                Job::Peacemaker => self.votes[s].is_some(),
                Job::Instigator => s != self.captain,
                Job::Witch => picks.len() >= 2 || !picks.contains(&s),
                _ => true,
            })
            .collect()
    }
    pub(crate) fn can_activate(&self, s: Seat) -> bool {
        let p = &self.crew[s];
        if !p.alive || p.shown || !self.open_window() {
            return false;
        }
        let fits = match p.job {
            Job::Agitator | Job::Minstrel | Job::Collector | Job::Cook | Job::Balancer => {
                self.stage == Stage::Rally
            }
            Job::Archivist | Job::Smuggler => self.stage == Stage::Prepare,
            Job::Seaman => {
                self.stage == Stage::Prepare && self.mate.is_some() && self.navigator.is_some()
            }
            Job::Advisor => self.stage == Stage::Mate && self.powers.adviser.is_none(),
            Job::Apothecary => {
                self.stage == Stage::Mate && self.living().iter().any(|&i| !self.crew[i].rest)
            }
            Job::Instigator
            | Job::Firebrand
            | Job::Peacemaker
            | Job::Troublemaker
            | Job::Strategist => self.stage == Stage::Count,
            Job::Witch => {
                (self.stage == Stage::Uprising
                    || self.stage == Stage::Map
                        && self
                            .sailed
                            .is_some_and(|card| card.kind() == crate::cards::Nav::Uprising))
                    && self.living().len() >= 2
            }
            Job::Gunsmith => p.guns > 0,
            Job::Captain => false,
            _ => true,
        };
        fits && (Self::pick_count(p.job) == 0 || !self.skill_targets(s, p.job, &[]).is_empty())
            && (!matches!(p.job, Job::Agitator | Job::Minstrel) || self.living().len() >= 2)
    }
    pub(crate) fn activate(
        &mut self,
        s: Seat,
        rng: &mut impl PluginRng,
        events: &mut Vec<NewEvent>,
    ) {
        let job = self.crew[s].job;
        self.crew[s].shown = true;
        self.crew[s].known_job = true;
        self.tell(
            events,
            format!("{}翻开人物牌「{}」。", self.name(s), job.name()),
        );
        if Self::pick_count(job) > 0 {
            self.interrupt = Some(Interrupt::Targets {
                owner: s,
                job,
                picks: vec![],
            });
            return;
        }
        match job {
            Job::Lookout => {
                self.prepare_top(rng);
                if let Some(c) = self.deck.last() {
                    self.remember(
                        s,
                        format!("眺望员 · 此刻的牌库顶为{}", c.kind().name()),
                        events,
                    );
                }
                self.interrupt = Some(Interrupt::Look { owner: s });
            }
            Job::Gunner => self.give(s, 2),
            Job::Gunsmith => self.crew[s].guns -= 1,
            Job::Balancer => self.powers.limited = true,
            Job::Firebrand => self.powers.half = true,
            Job::Seaman => {
                core::mem::swap(&mut self.mate, &mut self.navigator);
                self.tell(
                    events,
                    format!(
                        "交换徽章，{}任中尉，{}任领航员。",
                        self.name(self.mate.unwrap()),
                        self.name(self.navigator.unwrap())
                    ),
                );
            }
            Job::Cook => {
                let next = self.next_captain();
                self.tell(
                    events,
                    format!("主厨触发醉酒，{}接任船长。", self.name(next)),
                );
                self.next_round(next);
            }
            Job::Strategist => self.powers.refund = Some(s),
            Job::Advisor => self.powers.adviser = Some(s),
            _ => unreachable!("其他人物需要指定目标"),
        }
    }
    pub(crate) fn skill_pick(
        &mut self,
        t: Seat,
        _rng: &mut impl PluginRng,
        events: &mut Vec<NewEvent>,
    ) {
        let Some(Interrupt::Targets {
            owner,
            job,
            mut picks,
        }) = self.interrupt.take()
        else {
            unreachable!()
        };
        picks.push(t);
        if picks.len() < Self::pick_count(job) {
            self.interrupt = Some(Interrupt::Targets { owner, job, picks });
            return;
        }
        let names = picks
            .iter()
            .map(|&s| self.name(s))
            .collect::<Vec<_>>()
            .join("、");
        self.tell(events, format!("「{}」指定了{}。", job.name(), names));
        match job {
            Job::Mentor => {
                self.crew[t].shown = false;
                self.passed.retain(|&s| s != t);
            }
            Job::Agitator => self.powers.forced = picks,
            Job::Minstrel => self.powers.excluded = picks,
            Job::Collector => {
                let payees: Vec<_> = self.field_team().into_iter().filter(|&p| p != t).collect();
                if self.crew[t].guns == 1 && payees.len() > 1 {
                    self.interrupt = Some(Interrupt::Debt { payer: t });
                } else {
                    for p in payees {
                        self.transfer(t, p);
                    }
                }
            }
            Job::Archivist => self.powers.redraw = Some(t),
            Job::Smuggler => self.powers.extra = Some(t),
            Job::Apothecary => {
                self.crew[picks[0]].rest = false;
                self.crew[t].rest = true;
            }
            Job::Peacemaker => {
                self.crew[t].guns += self.votes[t].take().unwrap_or(0);
                self.powers.excluded.push(t);
                self.last_vote.clone_from(&self.votes);
            }
            Job::Instigator => self.interrupt = Some(Interrupt::AddAll { owner, target: t }),
            Job::Witch => {
                self.transfer(picks[0], t);
                self.transfer(picks[1], t);
            }
            Job::Troublemaker => self.powers.doubled = Some(t),
            Job::Thief => self.transfer(t, owner),
            _ => unreachable!("无需目标的人物在翻牌时已结算"),
        }
    }
}
