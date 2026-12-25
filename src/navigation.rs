//! 导航牌的保留、暗弃与重新签发。先移动船，再结算海域，最后执行牌上图标。

use crate::{
    cards::{Card, Nav, Ritual, Role},
    map::Site,
    state::{Board, Hand, Seat, Stage, private, public},
};
use alloc::{format, vec::Vec};
use plugin_sdk::{PluginRng, abi::*};
use serde_json::json;

impl Board {
    fn reshuffle(&mut self, rng: &mut impl PluginRng) {
        self.deck.append(&mut self.discard);
        rng.shuffle(&mut self.deck);
    }
    pub(crate) fn prepare_top(&mut self, rng: &mut impl PluginRng) {
        if self.deck.is_empty() {
            self.reshuffle(rng);
        }
    }
    pub(crate) fn draw_cards(&mut self, n: usize, rng: &mut impl PluginRng) -> Vec<Card> {
        (0..n)
            .map(|_| {
                self.prepare_top(rng);
                self.deck.pop().expect("履历以外尚有导航牌")
            })
            .collect()
    }
    pub(crate) fn hand_to(&mut self, s: Seat, cards: Vec<Card>, events: &mut Vec<NewEvent>) {
        self.serial += 1;
        let hand = Hand {
            tag: self.serial,
            cards,
        };
        let tickets: Vec<_> = (0..hand.cards.len()).map(|i| hand.ticket(i)).collect();
        events.push(private(
            self.id(s),
            "navigation_received",
            json!({"card_ids":tickets}),
        ));
        self.crew[s].hand = hand;
    }
    pub(crate) fn start_draw(&mut self, rng: &mut impl PluginRng, events: &mut Vec<NewEvent>) {
        if self.deck.len() < 4 {
            self.reshuffle(rng);
        }
        self.logbook.clear();
        let cards = self.draw_cards(
            if self.powers.extra == Some(self.captain) {
                3
            } else {
                2
            },
            rng,
        );
        self.hand_to(self.captain, cards, events);
        let mut cards = self.draw_cards(
            if self.mate.is_some() && self.powers.extra == self.mate {
                3
            } else {
                2
            },
            rng,
        );
        if let Some(mate) = self.mate {
            self.hand_to(mate, cards, events);
        } else {
            rng.shuffle(&mut cards);
            self.logbook.push(cards.pop().unwrap());
            self.discard.append(&mut cards);
        }
        self.stage = Stage::FileCaptain;
    }
    pub(crate) fn play_navigation(
        &mut self,
        s: Seat,
        index: usize,
        rng: &mut impl PluginRng,
        events: &mut Vec<NewEvent>,
    ) {
        let mut hand = core::mem::take(&mut self.crew[s].hand);
        let ticket = hand.ticket(index);
        let card = hand.cards.remove(index);
        self.discard.append(&mut hand.cards);
        if self.stage == Stage::Steer {
            self.sail(card, rng, events);
            return;
        }
        events.push(private(
            self.id(s),
            "card_sealed",
            json!({"card_id":ticket}),
        ));
        events.push(public(
            "logbook_sealed",
            json!({"seat":self.id(s),"summary":"一张暗牌放入航海日志"}),
        ));
        self.logbook.push(card);
        if self.stage == Stage::FileCaptain && self.mate.is_some() {
            self.stage = Stage::FileMate;
            return;
        }
        rng.shuffle(&mut self.logbook);
        if let Some(nav) = self.navigator {
            let cards = core::mem::take(&mut self.logbook);
            self.hand_to(nav, cards, events);
            self.stage = Stage::Steer;
        } else {
            let card = self.logbook.pop().unwrap();
            self.discard.append(&mut self.logbook);
            self.sail(card, rng, events);
        }
    }
    pub(crate) fn deny(&mut self, s: Seat, events: &mut Vec<NewEvent>) {
        self.record().relief.push(s);
        self.discard.append(&mut self.crew[s].hand.cards);
        self.crew[s].alive = false;
        self.navigator = None;
        self.powers.extra = None;
        self.powers.redraw = None;
        self.tell(
            events,
            format!("{}拒绝导航并离船，日志中的两张牌均暗弃。", self.name(s)),
        );
        self.stage = if self.positions(true).is_empty() {
            Stage::Prepare
        } else {
            Stage::Emergency
        };
    }
    fn sail(&mut self, card: Card, rng: &mut impl PluginRng, events: &mut Vec<NewEvent>) {
        let from = self.position();
        let to = from.advance(self.long, card.kind());
        self.sailed = Some(card);
        self.crew[self.captain].resume.push(card);
        self.track.push(to);
        self.record().course = Some(format!("{} → {}", card.kind().name(), to.name(self.long)));
        events.push(public("ship_sailed",json!({"from":from.point(self.long),"to":to.point(self.long),"card":card.kind().asset(),"seat":self.id(self.captain),"summary":format!("{} → {}",card.kind().name(),to.name(self.long))})));
        self.tell(
            events,
            format!(
                "{}的航海履历记入「{}」，驶至{}。",
                self.name(self.captain),
                card.kind().name(),
                to.name(self.long)
            ),
        );
        if self.long && !from.supplied() && to.supplied() {
            for s in self.living() {
                self.give(s, 3u8.saturating_sub(self.crew[s].guns));
            }
            self.tell(events, "越过补给线，在船者的枪筹补足至三枚。".into());
        }
        if let Some(port) = to.port(self.long) {
            self.finish(port, &format!("抵达{}", to.name(self.long)));
            return;
        }
        if to.site(self.long).is_some() && self.living().len() > 1 {
            self.stage = Stage::Map;
        } else {
            self.card_effect(rng, events);
        }
    }
    pub(crate) fn choose_crew(
        &mut self,
        t: Seat,
        rng: &mut impl PluginRng,
        events: &mut Vec<NewEvent>,
    ) {
        if self.stage == Stage::Recipient {
            self.tell(events, format!("{}受命观察导航牌。", self.name(t)));
            if self.sailed.unwrap().kind() == Nav::Mermaid {
                let len = self.discard.len();
                let recent = &mut self.discard[len.saturating_sub(3)..];
                rng.shuffle(recent);
                let seen = recent
                    .iter()
                    .map(|c| c.kind().name())
                    .collect::<Vec<_>>()
                    .join("、");
                self.remember(t, format!("美人鱼 · 打乱后的近期弃牌：{seen}"), events);
                self.end_navigation(self.captain);
            } else {
                self.prepare_top(rng);
                self.designated = t;
                self.stage = Stage::Spyglass;
                if let Some(c) = self.deck.last() {
                    self.remember(
                        t,
                        format!("望远镜 · 此刻的牌库顶为{}", c.kind().name()),
                        events,
                    );
                }
            }
            return;
        }
        let site = self.site().expect("海域行动对应图标");
        self.tell(
            events,
            format!(
                "{}对{}执行{}。",
                self.name(self.captain),
                self.name(t),
                site.name()
            ),
        );
        match site {
            Site::Search => {
                self.crew[t].examined = true;
                let p = &self.crew[t];
                let turned = if p.original != p.role {
                    "，已皈依教团"
                } else {
                    ""
                };
                self.remember(
                    self.captain,
                    format!(
                        "船舱搜查 · {}的身份牌是{}{}",
                        self.name(t),
                        p.original.name(),
                        turned
                    ),
                    events,
                );
            }
            Site::Flog => {
                self.crew[t].examined = true;
                let other: Vec<_> = [Role::Pirate, Role::Sailor, Role::Leader]
                    .into_iter()
                    .filter(|r| *r != self.crew[t].role.team())
                    .collect();
                let denied = other[rng.gen_range_usize(0..other.len())];
                self.crew[t].exclusions.push(denied);
                self.tell(
                    events,
                    format!(
                        "鞭刑公示：{}不属于{}阵营。",
                        self.name(t),
                        if denied == Role::Leader {
                            "教团"
                        } else {
                            denied.name()
                        }
                    ),
                );
            }
            Site::Silence => {
                self.crew[t].mute = true;
            }
            Site::Feed => {
                self.crew[t].alive = false;
                if self.crew[t].role == Role::Leader {
                    self.finish(Role::Leader, "邪教领袖被献给海怪");
                    return;
                }
            }
        }
        self.card_effect(rng, events);
    }
    fn card_effect(&mut self, _rng: &mut impl PluginRng, events: &mut Vec<NewEvent>) {
        let mut next = self.captain;
        match self.sailed.unwrap().kind() {
            Nav::Armed | Nav::Disarmed => {
                if let Some(s) = self.navigator.filter(|&s| self.crew[s].alive) {
                    if self.sailed.unwrap().kind() == Nav::Armed {
                        self.give(s, 1);
                    } else {
                        self.crew[s].guns = self.crew[s].guns.saturating_sub(1);
                    }
                }
            }
            Nav::RedRum | Nav::BlueRum => {
                next = self.next_captain();
                self.tell(events, format!("醉酒换任，{}接过日志。", self.name(next)));
            }
            Nav::Telescope | Nav::Mermaid if self.living().len() > 1 => {
                self.stage = Stage::Recipient;
                return;
            }
            Nav::Uprising => {
                self.stage = Stage::Uprising;
                return;
            }
            _ => {}
        }
        self.end_navigation(next);
    }
    pub(crate) fn begin_rite(&mut self, events: &mut Vec<NewEvent>) {
        let Some(rite) = self.rituals.pop() else {
            self.tell(events, "五张仪式牌均已翻开，本次起义没有新仪式。".into());
            self.end_navigation(self.captain);
            return;
        };
        self.revealed.push(rite);
        self.completed.clear();
        self.gifts.clear();
        self.stage = Stage::Rite;
        self.tell(events, format!("教团仪式「{}」，全员闭眼。", rite.name()));
    }
    pub(crate) fn answer_rite(&mut self, s: Seat, events: &mut Vec<NewEvent>) {
        self.completed.push(s);
        events.push(private(
            self.id(s),
            "rite_answered",
            json!({"confirmed":true}),
        ));
        if self.completed.len() != self.living().len() {
            return;
        }
        let lead = self.leader();
        if self.crew[lead].alive {
            match self.revealed.last().copied().unwrap() {
                Ritual::Conversion => {
                    if let Some(&p) = self.gifts.first() {
                        self.crew[p].role = Role::Cultist;
                        self.crew[p].met_leader = true;
                        events.push(private(
                            self.id(p),
                            "role_converted",
                            json!({"role":self.crew[p].role.assignment()}),
                        ));
                        self.remember(
                            p,
                            format!("皈依仪式 · 你现属教团，领袖是{}。", self.name(lead)),
                            events,
                        );
                        self.remember(
                            lead,
                            format!("皈依仪式 · {}已加入教团。", self.name(p)),
                            events,
                        );
                    }
                }
                Ritual::Stash => {
                    for p in core::mem::take(&mut self.gifts) {
                        self.give(p, 1);
                    }
                }
                Ritual::Search => {
                    let info = self
                        .field_team()
                        .into_iter()
                        .map(|p| format!("{}：{}", self.name(p), self.crew[p].original.name()))
                        .collect::<Vec<_>>()
                        .join("、");
                    self.remember(
                        lead,
                        format!("教团搜查 · 导航队展示的身份牌为{info}"),
                        events,
                    );
                }
            }
        }
        self.gifts.clear();
        self.completed.clear();
        self.end_navigation(self.captain);
    }
}
