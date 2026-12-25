//! 《险恶疑航》无状态规则入口。接入确定性随机流、席位裁剪、事件回放与模型动作。

#![cfg_attr(not(test), no_std)]
extern crate alloc;
#[cfg(not(test))]
extern crate std;

mod actions;
mod cards;
mod journal;
mod map;
mod navigation;
mod offers;
mod presentation;
mod skills;
mod state;
#[cfg(test)]
mod tests;
mod view;

use alloc::{collections::BTreeSet, vec::Vec};
use plugin_sdk::{AtpPlugin, PluginRng, abi::*, export_plugin};
use state::Board;

/// 以房间传入的完整状态裁决一场航行。
#[derive(Default)]
pub struct FeedTheKraken;
impl AtpPlugin for FeedTheKraken {
    fn init_game(
        &self,
        mut input: InitGameInput,
        rng: &mut impl PluginRng,
    ) -> Result<InitGameOutput, AbiError> {
        input.players.retain(|p| p.player_type != PlayerType::Gm);
        input.players.sort_unstable_by_key(|p| p.seat_no);
        if !(5..=11).contains(&input.players.len())
            || input.players.iter().any(|p| {
                p.id.trim().is_empty()
                    || p.display_name.trim().is_empty()
                    || p.seat_no == 0
                    || p.player_type == PlayerType::Npc
            })
            || input
                .players
                .iter()
                .map(|p| &p.id)
                .collect::<BTreeSet<_>>()
                .len()
                != input.players.len()
            || input
                .players
                .windows(2)
                .any(|v| v[0].seat_no == v[1].seat_no)
        {
            return Err(AbiError::new(
                "invalid_players",
                "需要 5 至 11 名有效船员，标识与座次必须唯一",
            ));
        }
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "snake_case")]
        enum Voyage {
            Short,
            Long,
        }
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Config {
            voyage: Option<Voyage>,
        }
        let config: Config = serde_json::from_value(input.config)
            .map_err(|_| AbiError::new("invalid_config", "航线设置无效"))?;
        let long = matches!(config.voyage, Some(Voyage::Long));
        if long && input.players.len() < 7 {
            return Err(AbiError::new("invalid_config", "长途航线至少需要 7 人"));
        }
        let seats = input
            .players
            .into_iter()
            .map(|p| PlayerSeatView {
                actor_id: p.id,
                seat_no: p.seat_no,
                display_name: p.display_name,
            })
            .collect();
        let mut b = Board::new(input.room_id, seats, rng);
        let mut events = Vec::new();
        b.embark(long, rng, &mut events);
        Ok(InitGameOutput {
            state: PluginState {
                phase: b.phase(),
                data: b.encode()?,
                identities: b.identities(),
            },
            events,
        })
    }
    fn project_view(&self, i: ProjectViewInput) -> Result<ProjectedView, AbiError> {
        Ok(Board::decode(i.state.data)?.project(&i.viewer))
    }
    fn project_presentation(
        &self,
        i: ProjectPresentationInput,
    ) -> Result<Option<Presentation>, AbiError> {
        Ok(presentation::from_events(&i.viewer, &i.step_events))
    }
    fn validate_action(&self, i: ValidateActionInput) -> Result<ValidationResult, AbiError> {
        Ok(
            match Board::decode(i.state)?.validate(&i.actor_id, &i.action) {
                Ok(_) => ValidationResult::Valid,
                Err(e) => ValidationResult::Invalid {
                    code: e.code,
                    message: e.message,
                    hint: Some(
                        "请核对本阶段的职务、候选人和枪筹范围。密封及掌舵只能提交当前手牌编号。"
                            .into(),
                    ),
                },
            },
        )
    }
    fn apply_action(
        &self,
        i: ApplyActionInput,
        rng: &mut impl PluginRng,
    ) -> Result<ApplyActionOutput, AbiError> {
        let mut state = i.state;
        let mut b = Board::decode(state.data)?;
        let who = b.validate(&i.actor_id, &i.action)?;
        let before = b.interrupt.clone();
        let old_actor = b.actor();
        let mut events = Vec::new();
        b.apply(who, &i.action, rng, &mut events);
        let phase = b.phase();
        let reenter_phase = phase.name == state.phase.name
            && phase.round_num == state.phase.round_num
            && (phase.active_speaker_id != state.phase.active_speaker_id
                || before != b.interrupt
                || matches!(i.action.action_type.as_str(), "activate" | "redraw")
                || i.action.action_type == "speak" && old_actor == Some(who));
        state.phase = phase;
        state.data = b.encode()?;
        Ok(ApplyActionOutput {
            state,
            events,
            reenter_phase,
        })
    }
    fn check_victory(&self, i: CheckVictoryInput) -> Result<Option<VictoryResult>, AbiError> {
        Ok(Board::decode(i.state)?.victory())
    }
    fn get_fallback_action(&self, i: FallbackActionInput) -> Result<Option<GameAction>, AbiError> {
        Ok(Board::decode(i.state.data)?.fallback(&i.actor_id))
    }
}
export_plugin!(FeedTheKraken);
