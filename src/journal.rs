//! 逐轮航海纪要。只存公示内容，座位下标与投影中的 crew 顺序一致。

use crate::state::{Board, Seat, Stage};
use alloc::{string::String, vec::Vec};
use serde::{Deserialize, Serialize};

/// 一轮只结算一次哗变。换任、跳船和交换徽章前的职务变动也保留在公报里。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct RoundLog {
    round: u32,
    captain: Seat,
    mate: Option<Seat>,
    navigator: Option<Seat>,
    pub(crate) relief: Vec<Seat>,
    pub(crate) news: Vec<String>,
    pub(crate) speech: Vec<(Seat, String)>,
    #[serde(default)]
    omitted: usize,
    pub(crate) course: Option<String>,
    ballot: Option<Ballot>,
}

/// 原始亮筹、修正后留在桌面的实筹和有效票分开保存。绝不记录手中余筹。
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Ballot {
    shown: Vec<Option<u8>>,
    stakes: Vec<Option<u8>>,
    points: Vec<u8>,
    doubled: Option<Seat>,
    ineligible: Vec<Seat>,
    limited: bool,
    half: bool,
    threshold: u8,
    total: u16,
    tied: Vec<Seat>,
    status: String,
    winner: Option<Seat>,
}

impl Board {
    /// 只限制每次投影发送的发言副本。原始 player_spoke 事件按回放时间线保留。
    pub(crate) fn record_speech(&mut self, s: Seat, content: &str) {
        self.record().speech.push((s, content.into()));
        // 预算包括正文、座号和数组序列化开销，优先保留最近的完整发言。
        let mut budget = 32 * 1024usize;
        for r in self.rounds.iter_mut().rev() {
            let mut keep = 0;
            for (_, text) in r.speech.iter().rev() {
                let cost = text.len() + 192;
                if cost > budget {
                    budget = 0;
                    break;
                }
                budget -= cost;
                keep += 1;
            }
            let remove = r.speech.len() - keep;
            r.speech.drain(..remove);
            r.omitted += remove;
        }
    }

    /// 获取当前轮的公开记录，换任后即另起一轮。
    pub(crate) fn record(&mut self) -> &mut RoundLog {
        if self.rounds.last().is_none_or(|r| r.round != self.round) {
            self.rounds.push(RoundLog {
                round: self.round,
                ..RoundLog::default()
            });
        }
        let r = self.rounds.last_mut().unwrap();
        r.captain = self.captain;
        r.mate = self.mate;
        r.navigator = self.navigator;
        r
    }

    /// 面板与裁决共用同一套计票规则。
    pub(crate) fn vote_points(&self, s: Seat) -> u8 {
        self.votes[s].unwrap_or(0) * if self.powers.doubled == Some(s) { 2 } else { 1 }
    }

    pub(crate) fn vote_total(&self) -> u16 {
        (0..self.crew.len())
            .map(|s| u16::from(self.vote_points(s)))
            .sum()
    }

    /// 收齐后方可调用，最终结果必须在退筹和换任之前截取。
    pub(crate) fn record_ballot(&mut self, settled: bool, winner: Option<Seat>) {
        debug_assert!(matches!(self.stage, Stage::Count | Stage::Tie));
        let status = match (settled, winner, self.stage) {
            (true, Some(_), _) => "哗变成功",
            (true, None, _) if self.vote_total() >= u16::from(self.threshold()) => "无合资格人选",
            (true, None, _) => "哗变未成",
            (_, _, Stage::Tie) => "并列待排除",
            _ => "亮筹待结算",
        };
        let shown = self
            .record()
            .ballot
            .take()
            .map(|v| v.shown)
            .unwrap_or_else(|| self.votes.clone());
        let ballot = Ballot {
            shown,
            stakes: self.votes.clone(),
            points: (0..self.crew.len()).map(|s| self.vote_points(s)).collect(),
            doubled: self.powers.doubled,
            ineligible: self
                .voters()
                .into_iter()
                .filter(|&s| self.crew[s].mute)
                .collect(),
            limited: self.powers.limited,
            half: self.powers.half,
            threshold: self.threshold(),
            total: self.vote_total(),
            tied: self.tied.clone(),
            status: status.into(),
            winner,
        };
        self.record().ballot = Some(ballot);
    }
}
