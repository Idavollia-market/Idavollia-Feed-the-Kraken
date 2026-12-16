//! 仅从已获授权的增量事件生成暗牌入日志与公开航向演出。

use alloc::format;
use plugin_sdk::{CueBuilder, PresentationBuilder, abi::*};

pub(crate) fn from_events(viewer: &ViewerContext, events: &[GameEvent]) -> Option<Presentation> {
    let mut batch = PresentationBuilder::new(format!("kraken-{}", events.last()?.seq));
    let private = events
        .iter()
        .find(|e| {
            e.event_type == "card_sealed"
                && viewer.access == ViewerAccess::Player
                && e.actor_id.as_deref() == Some(&viewer.viewer_id)
        })
        .and_then(|e| e.payload["card_id"].as_str());
    for e in events {
        match e.event_type.as_str() {
            "logbook_sealed" => {
                let seat = e.payload["seat"].as_str()?;
                let (from, subject) = if let Some(id) = private {
                    (
                        BoardAnchor::instance(id),
                        MotionSubject::instance(id, Some("back".into()), None),
                    )
                } else {
                    (BoardAnchor::seat(seat), MotionSubject::asset("back", None))
                };
                batch.push(
                    CueBuilder::new(MotionKind::Insert)
                        .from(from)
                        .to(BoardAnchor::pile("logbook"))
                        .subject(subject)
                        .face(CardFace::Down)
                        .title("密封航向"),
                );
            }
            "ship_sailed" => {
                let asset = e.payload["card"].as_str()?;
                batch.push(
                    CueBuilder::new(MotionKind::Move)
                        .from(BoardAnchor::pile("logbook"))
                        .to(BoardAnchor::instance("last_course"))
                        .subject(MotionSubject::asset(asset, None))
                        .face(CardFace::Up)
                        .title("航向揭晓"),
                );
            }
            _ => {}
        }
    }
    batch.build()
}
