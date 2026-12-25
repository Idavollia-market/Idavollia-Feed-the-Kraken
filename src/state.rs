//! 船上席位、导航队和未决事项。牌库、密投与人物只保存在权威状态。

use crate::{
    cards::{Card, Job, Ritual, Role},
    journal::RoundLog,
    map::{Hex, Site},
};
use alloc::{collections::BTreeMap, format, string::String, vec, vec::Vec};
use plugin_sdk::{PluginRng, abi::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub(crate) type Seat = usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Stage {
    Mate,
    Navigator,
    Rally,
    Discussion,
    Vote,
    Count,
    Tie,
    Prepare,
    FileCaptain,
    FileMate,
    Steer,
    Emergency,
    Map,
    Recipient,
    Spyglass,
    Uprising,
    Rite,
    Over,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Hand {
    pub(crate) tag: u32,
    pub(crate) cards: Vec<Card>,
}
impl Hand {
    pub(crate) fn ticket(&self, index: usize) -> String {
        format!("nav-{}-{}", self.tag, index + 1)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Crew {
    pub(crate) original: Role,
    pub(crate) role: Role,
    pub(crate) job: Job,
    pub(crate) shown: bool,
    pub(crate) known_job: bool,
    pub(crate) alive: bool,
    pub(crate) mute: bool,
    pub(crate) met_leader: bool,
    pub(crate) examined: bool,
    pub(crate) exclusions: Vec<Role>,
    pub(crate) guns: u8,
    pub(crate) rest: bool,
    pub(crate) resume: Vec<Card>,
    pub(crate) hand: Hand,
    pub(crate) notes: Vec<String>,
}
impl Crew {
    fn new(role: Role, job: Job) -> Self {
        Self {
            original: role,
            role,
            job,
            shown: false,
            known_job: false,
            alive: true,
            mute: false,
            met_leader: false,
            examined: false,
            exclusions: vec![],
            guns: 3,
            rest: false,
            resume: vec![],
            hand: Hand::default(),
            notes: vec![],
        }
    }
}

/// 短时人物效果与公开讨论均在任命新一轮时清除。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Modifiers {
    pub(crate) adviser: Option<Seat>,
    pub(crate) forced: Vec<Seat>,
    pub(crate) excluded: Vec<Seat>,
    pub(crate) limited: bool,
    pub(crate) half: bool,
    pub(crate) doubled: Option<Seat>,
    pub(crate) refund: Option<Seat>,
    pub(crate) reset_instigator: Option<Seat>,
    pub(crate) redraw: Option<Seat>,
    pub(crate) extra: Option<Seat>,
    pub(crate) councils: Vec<Stage>,
    pub(crate) spoken: Vec<Seat>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Interrupt {
    Targets {
        owner: Seat,
        job: Job,
        picks: Vec<Seat>,
    },
    Look {
        owner: Seat,
    },
    AddAll {
        owner: Seat,
        target: Seat,
    },
    Debt {
        payer: Seat,
    },
}
impl Interrupt {
    pub(crate) fn actor(&self) -> Seat {
        match self {
            Self::Targets { owner, .. } | Self::Look { owner } => *owner,
            Self::AddAll { target, .. } => *target,
            Self::Debt { payer } => *payer,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Board {
    pub(crate) room_id: String,
    pub(crate) seats: Vec<PlayerSeatView>,
    pub(crate) crew: Vec<Crew>,
    pub(crate) long: bool,
    pub(crate) stage: Stage,
    pub(crate) round: u32,
    pub(crate) captain: Seat,
    pub(crate) mate: Option<Seat>,
    pub(crate) navigator: Option<Seat>,
    pub(crate) designated: Seat,
    pub(crate) deck: Vec<Card>,
    pub(crate) discard: Vec<Card>,
    pub(crate) logbook: Vec<Card>,
    pub(crate) serial: u32,
    pub(crate) sailed: Option<Card>,
    pub(crate) track: Vec<Hex>,
    pub(crate) rituals: Vec<Ritual>,
    pub(crate) revealed: Vec<Ritual>,
    pub(crate) completed: Vec<Seat>,
    pub(crate) gifts: Vec<Seat>,
    pub(crate) passed: Vec<Seat>,
    pub(crate) votes: Vec<Option<u8>>,
    pub(crate) last_vote: Vec<Option<u8>>,
    pub(crate) tied: Vec<Seat>,
    pub(crate) powers: Modifiers,
    pub(crate) interrupt: Option<Interrupt>,
    pub(crate) winner: Option<Role>,
    pub(crate) ending: String,
    pub(crate) log: Vec<String>,
    #[serde(default)]
    pub(crate) dialogue: Vec<String>,
    #[serde(default)]
    pub(crate) rounds: Vec<RoundLog>,
}
impl Board {
    pub(crate) fn new(
        room_id: String,
        seats: Vec<PlayerSeatView>,
        rng: &mut impl PluginRng,
    ) -> Self {
        let n = seats.len();
        let pirates = match n {
            5..=7 => 2,
            8..=9 => 3,
            _ => 4,
        };
        let sailors = match n {
            5 | 6 => 3,
            7 | 8 => 4,
            _ => 5,
        };
        let mut roles = vec![Role::Pirate; pirates];
        roles.extend(vec![Role::Sailor; sailors]);
        if n == 5 {
            rng.shuffle(&mut roles);
            roles.pop();
        }
        roles.push(Role::Leader);
        if n == 11 {
            roles.push(Role::Cultist);
        }
        rng.shuffle(&mut roles);
        let mut jobs: Vec<_> = Job::ALL
            .into_iter()
            .filter(|j| *j != Job::Captain)
            .collect();
        rng.shuffle(&mut jobs);
        let crew = roles
            .into_iter()
            .zip(jobs)
            .map(|(role, job)| Crew::new(role, job))
            .collect();
        let captain = rng.gen_range_usize(0..n);
        Self {
            room_id,
            seats,
            crew,
            long: false,
            stage: Stage::Mate,
            round: 1,
            captain,
            mate: None,
            navigator: None,
            designated: 0,
            deck: vec![],
            discard: vec![],
            logbook: vec![],
            serial: 0,
            sailed: None,
            track: vec![Hex::default()],
            rituals: vec![],
            revealed: vec![],
            completed: vec![],
            gifts: vec![],
            passed: vec![],
            votes: vec![None; n],
            last_vote: vec![],
            tied: vec![],
            powers: Modifiers::default(),
            interrupt: None,
            winner: None,
            ending: String::new(),
            log: vec![],
            dialogue: vec![],
            rounds: vec![],
        }
    }
    pub(crate) fn decode(data: Value) -> Result<Self, AbiError> {
        serde_json::from_value(data).map_err(|_| AbiError::new("invalid_state", "航海存档格式无效"))
    }
    pub(crate) fn encode(&self) -> Result<Value, AbiError> {
        serde_json::to_value(self).map_err(|_| AbiError::new("invalid_state", "无法编码航海存档"))
    }
    pub(crate) fn id(&self, s: Seat) -> &str {
        &self.seats[s].actor_id
    }
    pub(crate) fn name(&self, s: Seat) -> &str {
        &self.seats[s].display_name
    }
    pub(crate) fn seat(&self, id: &str) -> Option<Seat> {
        self.seats.iter().position(|p| p.actor_id == id)
    }
    pub(crate) fn living(&self) -> Vec<Seat> {
        (0..self.crew.len())
            .filter(|&s| self.crew[s].alive)
            .collect()
    }
    pub(crate) fn leader(&self) -> Seat {
        self.crew
            .iter()
            .position(|p| p.role == Role::Leader)
            .expect("开局必有教主")
    }
    pub(crate) fn position(&self) -> Hex {
        *self.track.last().expect("航迹从蟹岛开始")
    }
    pub(crate) fn site(&self) -> Option<Site> {
        self.position().site(self.long)
    }
    pub(crate) fn field_team(&self) -> Vec<Seat> {
        [Some(self.captain), self.mate, self.navigator]
            .into_iter()
            .flatten()
            .collect()
    }
    pub(crate) fn identities(&self) -> BTreeMap<String, PlayerIdentity> {
        // 皈依只修改船员规则身份。舱室和私密事件始终按具体席位分发。
        self.seats
            .iter()
            .map(|seat| {
                (
                    seat.actor_id.clone(),
                    PlayerIdentity {
                        role_id: None,
                        team_id: None,
                    },
                )
            })
            .collect()
    }
    pub(crate) fn positions(&self, emergency: bool) -> Vec<Seat> {
        let others: Vec<_> = self
            .living()
            .into_iter()
            .filter(|s| *s != self.captain)
            .collect();
        let available = others.iter().filter(|s| !self.crew[**s].rest).count();
        others
            .into_iter()
            .filter(|s| {
                Some(*s) != self.mate && (emergency || available < 2 || !self.crew[*s].rest)
            })
            .collect()
    }
    pub(crate) fn actor(&self) -> Option<Seat> {
        if let Some(side) = &self.interrupt {
            return Some(side.actor());
        }
        match self.stage {
            Stage::Mate => Some(self.powers.adviser.unwrap_or(self.captain)),
            Stage::FileMate => self.mate,
            Stage::Steer => self.navigator,
            Stage::Spyglass | Stage::Tie => Some(self.designated),
            Stage::Vote | Stage::Rite | Stage::Discussion | Stage::Over => None,
            _ => Some(self.captain),
        }
    }
    pub(crate) fn open_window(&self) -> bool {
        self.interrupt.is_none()
            && !matches!(
                self.stage,
                Stage::Vote | Stage::Rite | Stage::Over | Stage::Spyglass
            )
    }
    /// 同一阶段的协议标识和中文名。免安装房客直接从投影取得中文名。
    pub(crate) fn phase_names(&self) -> (&'static str, &'static str) {
        if self.interrupt.is_some() {
            return ("skill", "人物能力");
        }
        match self.stage {
            Stage::Mate => ("mate", "任命中尉"),
            Stage::Navigator => ("navigator", "任命领航员"),
            Stage::Rally => ("rally", "忠诚质询"),
            Stage::Discussion => ("discussion", "甲板议事"),
            Stage::Vote => ("vote", "秘密投筹"),
            Stage::Count => ("count", "同时亮筹"),
            Stage::Tie => ("tie", "哗变平票"),
            Stage::Prepare => ("prepare", "准备出航"),
            Stage::FileCaptain => ("captain_cards", "船长密封日志"),
            Stage::FileMate => ("mate_cards", "中尉密封日志"),
            Stage::Steer => ("steer", "领航决断"),
            Stage::Emergency => ("emergency", "紧急任命"),
            Stage::Map => ("map", "海域行动"),
            Stage::Recipient => ("recipient", "指定观察者"),
            Stage::Spyglass => ("spyglass", "查看牌库顶"),
            Stage::Uprising => ("uprising", "教团起义"),
            Stage::Rite => ("rite", "闭眼仪式"),
            Stage::Over => ("over", "航程结束"),
        }
    }
    pub(crate) fn phase(&self) -> Phase {
        let concurrent = self.open_window()
            || self.interrupt.is_none() && matches!(self.stage, Stage::Vote | Stage::Rite);
        Phase {
            name: self.phase_names().0.into(),
            round_num: self.round,
            floor_mode: if concurrent {
                FloorMode::Concurrent
            } else {
                FloorMode::Sequential
            },
            active_speaker_id: self.actor().map(|s| self.id(s).into()),
        }
    }
    pub(crate) fn tell(&mut self, events: &mut Vec<NewEvent>, msg: String) {
        events.push(public("ship_news", json!({"summary":msg})));
        self.record().news.push(msg.clone());
        self.log.push(msg);
        if self.log.len() > 15 {
            self.log.remove(0);
        }
    }
    pub(crate) fn remember(&mut self, s: Seat, note: String, events: &mut Vec<NewEvent>) {
        events.push(private(self.id(s), "private_note", json!({"note":note})));
        self.crew[s].notes.push(note);
    }
    pub(crate) fn ballot_hidden(&self) -> bool {
        matches!(self.stage, Stage::Vote | Stage::Count | Stage::Tie)
    }
    pub(crate) fn supply(&self) -> u8 {
        let escrow: u8 = if matches!(self.stage, Stage::Count | Stage::Tie) {
            self.votes.iter().flatten().copied().sum()
        } else {
            0
        };
        40 - self.crew.iter().map(|p| p.guns).sum::<u8>() - escrow
    }
    pub(crate) fn give(&mut self, s: Seat, n: u8) {
        self.crew[s].guns += n.min(self.supply());
    }
    pub(crate) fn transfer(&mut self, from: Seat, to: Seat) {
        if self.crew[from].guns > 0 {
            self.crew[from].guns -= 1;
            self.crew[to].guns += 1;
        }
    }
    pub(crate) fn next_captain(&self) -> Seat {
        (1..self.crew.len())
            .map(|i| (self.captain + i) % self.crew.len())
            .filter(|&s| self.crew[s].alive && !self.crew[s].mute)
            .min_by_key(|&s| self.crew[s].resume.len())
            .unwrap_or(self.captain)
    }
    pub(crate) fn next_round(&mut self, who: Seat) {
        self.record();
        self.round += 1;
        self.stage = Stage::Mate;
        self.captain = who;
        self.mate = None;
        self.navigator = None;
        self.votes.fill(None);
        self.tied.clear();
        self.completed.clear();
        self.powers = Modifiers::default();
        self.passed.clear();
        if self.positions(false).is_empty() {
            self.stage = Stage::Rally;
        }
        self.record();
    }
    pub(crate) fn end_navigation(&mut self, who: Seat) {
        for p in &mut self.crew {
            p.rest = false;
        }
        let n = self.seats.len();
        if n >= 9 {
            self.crew[self.captain].rest = true;
        }
        if n >= 7
            && let Some(s) = self.mate
        {
            self.crew[s].rest = true;
        }
        if let Some(s) = self.navigator {
            self.crew[s].rest = true;
        }
        self.next_round(who)
    }
    pub(crate) fn finish(&mut self, team: Role, reason: &str) {
        self.winner = Some(team);
        self.ending = reason.into();
        self.stage = Stage::Over;
        let summary = self.victory().unwrap().summary;
        self.record().news.push(summary);
    }
    pub(crate) fn victory(&self) -> Option<VictoryResult> {
        let win = self.winner?;
        let winner_ids: Vec<_> = self
            .crew
            .iter()
            .enumerate()
            .filter(|(_, p)| p.role.team() == win)
            .map(|(s, _)| self.id(s).into())
            .collect();
        let faction = if win == Role::Leader {
            "教团"
        } else {
            win.name()
        };
        let summary = if winner_ids.is_empty() {
            format!("{}。原{}均已皈依，本局无人获胜。", self.ending, faction)
        } else {
            format!("{}，{}阵营获胜。", self.ending, faction)
        };
        Some(VictoryResult {
            winning_teams: vec![win.asset().into()],
            winner_ids,
            reason: self.ending.clone(),
            summary,
        })
    }
}

pub(crate) fn public(kind: &str, payload: Value) -> NewEvent {
    NewEvent {
        event_type: kind.into(),
        actor_id: None,
        payload,
        visibility: VisibilityScope::Public,
    }
}
pub(crate) fn private(id: &str, kind: &str, payload: Value) -> NewEvent {
    NewEvent {
        event_type: kind.into(),
        actor_id: Some(id.into()),
        payload,
        visibility: VisibilityScope::Players {
            targets: vec![id.into()],
        },
    }
}
