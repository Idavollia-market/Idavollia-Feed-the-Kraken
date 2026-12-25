//! 独立核对人数、实物牌表、海图、人物时序、暗牌交接和所有视角的确定性结算。

use super::*;
use crate::{
    cards::{Card, Job, Nav, Ritual, Role},
    map::{Hex, Site},
    state::{Board, Interrupt, Seat, Stage},
};
use serde_json::{Value, json};
use std::collections::BTreeSet;

struct TestRng(u64);

impl PluginRng for TestRng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0.rotate_left(23)
    }
}

fn players(count: usize) -> Vec<RoomPlayer> {
    (1..=count)
        .map(|seat| RoomPlayer {
            id: format!("member-{seat}"),
            seat_no: seat as u32,
            display_name: format!("船员{seat}"),
            player_type: PlayerType::LocalHuman,
        })
        .collect()
}

fn initial(players: Vec<RoomPlayer>, rng: &mut TestRng) -> Result<InitGameOutput, AbiError> {
    configured(players, rng, false)
}

fn configured(
    players: Vec<RoomPlayer>,
    rng: &mut TestRng,
    long: bool,
) -> Result<InitGameOutput, AbiError> {
    FeedTheKraken.init_game(
        InitGameInput {
            room_id: "test-voyage".into(),
            players,
            config: json!({"voyage":if long {"long"}else{"short"}}),
            rng_seed: 0,
        },
        rng,
    )
}

fn action(kind: &str, payload: Value) -> GameAction {
    GameAction {
        action_type: kind.into(),
        payload,
        client_req_id: None,
        expected_phase_seq: None,
    }
}

fn submit(
    board: &mut Board,
    rng: &mut TestRng,
    seat: Seat,
    kind: &str,
    payload: Value,
) -> Vec<NewEvent> {
    let cmd = action(kind, payload);
    board.validate(board.id(seat), &cmd).unwrap_or_else(|err| {
        panic!(
            "{:?} · {kind} · {}: {}",
            board.stage,
            board.id(seat),
            err.message
        )
    });
    let mut events = Vec::new();
    board.apply(seat, &cmd, rng, &mut events);
    events
}

fn start(count: usize, long: bool, seed: u64) -> (Board, TestRng) {
    let mut rng = TestRng(seed);
    let snapshot = configured(players(count), &mut rng, long).unwrap();
    let board = Board::decode(snapshot.state.data).unwrap();
    (board, rng)
}

fn viewer(board: &Board, seat: Option<Seat>) -> ViewerContext {
    ViewerContext {
        viewer_id: seat.map_or("observer", |i| board.id(i)).into(),
        access: if seat.is_some() {
            ViewerAccess::Player
        } else {
            ViewerAccess::Spectator
        },
        role_id: None,
        team_id: None,
    }
}

fn choose(board: &mut Board, rng: &mut TestRng, seat: Seat, kind: &str, target: Seat) {
    let payload = json!({"target_id":board.id(target)});
    submit(board, rng, seat, kind, payload);
}

fn stage_components(view: &ProjectedView) -> Vec<&StageComponent> {
    fn walk<'a>(node: &'a LayoutNode, out: &mut Vec<&'a StageComponent>) {
        match node {
            LayoutNode::Item { content, props } => {
                if matches!(content, StageComponent::NamedSandboxPanel { .. }) {
                    assert_eq!(props.height, Some(LayoutSize::Auto));
                }
                out.push(content);
            }
            LayoutNode::Row { children, .. } | LayoutNode::Column { children, .. } => {
                for child in children {
                    walk(child, out);
                }
            }
        }
    }
    let mut out = Vec::new();
    for dir in &view.ui_directives {
        if let UiDirective::Layout { root } = dir {
            walk(root, &mut out);
        }
    }
    out
}

#[test]
fn split_voyage_panels_keep_seat_actions() {
    for long in [false, true] {
        let (board, _) = start(7, long, 17);
        let spectator = viewer(&board, None);
        let helm = viewer(&board, board.actor());
        for audience in [&helm, &spectator] {
            let view = board.project(audience);
            let leaves = stage_components(&view);
            assert!(
                leaves
                    .iter()
                    .all(|item| matches!(item, StageComponent::NamedSandboxPanel { .. }))
            );
            let wire = json!(view.ui_directives);
            assert_eq!(wire[0]["component"], "layout");
            let row = &wire[0]["root"];
            assert_eq!(row["kind"], "row");
            let panels = row["children"].as_array().unwrap();
            assert_eq!(panels.len(), 2);
            assert_eq!(panels[0]["content"]["panel_id"], "map");
            let side = panels[1]["children"].as_array().unwrap();
            let mut expected = vec!["crew"];
            if !board.log.is_empty() {
                expected.push("logbook");
            }
            if !board.dialogue.is_empty() {
                expected.push("dialogue");
            }
            assert_eq!(side.len(), expected.len());
            for (node, id) in side.iter().zip(expected) {
                assert_eq!(node["content"]["panel_id"], id);
            }
            if audience.access == ViewerAccess::Player {
                let appoint = view
                    .allowed_actions
                    .iter()
                    .find(|action| action.action_type == "appoint")
                    .expect("船长应可任命中尉");
                let options = appoint.payload_schema["properties"]["target_id"]["oneOf"]
                    .as_array()
                    .expect("目标候选应使用带标题的 oneOf");
                assert_eq!(options.len(), 6);
                assert!(options.iter().all(|entry| entry["const"].is_string()
                    && entry["title"].as_str().is_some_and(|t| !t.is_empty())));
            } else {
                assert!(view.allowed_actions.is_empty());
                assert_eq!(view.private_state, json!({}));
            }
            assert!(
                view.ui_directives[1..]
                    .iter()
                    .all(|item| matches!(item, UiDirective::SecretDrawer { .. }))
            );
        }
    }
}

#[test]
fn validates_real_seats_after_removing_gm() {
    let good = players(5);
    let mut with_gm = good.clone();
    with_gm.reverse();
    with_gm.push(RoomPlayer {
        id: "gm".into(),
        display_name: String::new(),
        seat_no: 0,
        player_type: PlayerType::Gm,
    });
    let result = initial(with_gm, &mut TestRng(5)).unwrap();
    let board = Board::decode(result.state.data).unwrap();
    assert_eq!(board.seats.first().unwrap().seat_no, 1);
    assert_eq!(board.crew.len(), 5);
    for (index, value) in [
        "zero",
        "duplicate",
        "blank_id",
        "blank_name",
        "duplicate_id",
        "npc",
    ]
    .into_iter()
    .enumerate()
    {
        let mut invalid = good.clone();
        match index {
            0 => invalid[2].seat_no = 0,
            1 => invalid[2].seat_no = 1,
            2 => invalid[2].id = " ".into(),
            3 => invalid[2].display_name = " ".into(),
            4 => invalid[2].id = invalid[0].id.clone(),
            _ => invalid[2].player_type = PlayerType::Npc,
        }
        assert!(initial(invalid, &mut TestRng(5)).is_err(), "{value}");
    }
    assert!(initial(players(4), &mut TestRng(1)).is_err());
    assert!(initial(players(12), &mut TestRng(1)).is_err());
}

#[test]
fn published_counts_and_seed_match_every_player_count() {
    let mut five_pirates = BTreeSet::new();
    for count in 5..=11 {
        for seed in 0..20 {
            let mut first = TestRng(seed);
            let mut second = TestRng(seed);
            let before = initial(players(count), &mut first).unwrap();
            assert_eq!(before, initial(players(count), &mut second).unwrap());
            assert_eq!(first.0, second.0);
            let board = Board::decode(before.state.data).unwrap();
            assert_eq!(board.crew.len(), count);
            let tally = |role| board.crew.iter().filter(|p| p.role == role).count();
            assert_eq!(tally(Role::Leader), 1);
            assert_eq!(tally(Role::Cultist), usize::from(count == 11));
            if count == 5 {
                five_pirates.insert(tally(Role::Pirate));
            } else {
                assert_eq!(tally(Role::Pirate), [2, 2, 3, 3, 4, 4][count - 6]);
            }
            let jobs: BTreeSet<_> = board.crew.iter().map(|p| p.job as u8).collect();
            assert_eq!(jobs.len(), count);
            assert!(!jobs.contains(&(Job::Captain as u8)));
            assert_eq!(board.supply(), 40 - 3 * count as u8);
            assert!(
                board
                    .validate(
                        board.id(0),
                        &action("choose_voyage", json!({"voyage":"long"}))
                    )
                    .is_err()
            );
            assert_eq!(
                configured(players(count), &mut TestRng(seed), true).is_ok(),
                count >= 7
            );
            assert_eq!(board.stage, Stage::Mate);
            assert_eq!(board.deck.len(), 19);
        }
    }
    assert_eq!(five_pirates, BTreeSet::from([1, 2]));
    for (long, expected) in [
        (false, [0, 2, 5, 5, 2, 2, 3]),
        (true, [2, 2, 5, 6, 2, 2, 4]),
    ] {
        let (board, _) = start(7, long, 3);
        assert_eq!(
            Nav::ALL.map(|nav| board.deck.iter().filter(|card| card.kind() == nav).count()),
            expected
        );
        assert_eq!(
            board
                .rituals
                .iter()
                .filter(|&&r| r == Ritual::Conversion)
                .count(),
            3
        );
        assert_eq!(board.rituals.len(), 5);
    }
}

#[test]
fn printed_arrows_sites_and_final_ports_are_reachable() {
    for (long, total, sites) in [(false, 28, [3, 0, 0, 2]), (true, 31, [4, 2, 1, 3])] {
        let mut visited = BTreeSet::new();
        let mut pending = vec![Hex::default()];
        let mut actions = [0; 4];
        let mut teams = BTreeSet::new();
        while let Some(h) = pending.pop() {
            if !visited.insert((h.x, h.y)) {
                continue;
            }
            assert!(h.point(long).iter().all(|p| (0..1000).contains(p)));
            if let Some(team) = h.port(long) {
                teams.insert(team.name());
                continue;
            }
            if let Some(site) = h.site(long) {
                actions[site as usize] += 1;
            }
            for nav in [Nav::RedRum, Nav::Uprising, Nav::BlueRum] {
                let next = h.advance(long, nav);
                assert!(next.y > h.y);
                pending.push(next);
            }
        }
        assert_eq!(visited.len(), total);
        assert_eq!(actions, sites);
        assert_eq!(teams.len(), 3);
    }
    assert_eq!(
        Hex { x: 0, y: 2 }.advance(false, Nav::Uprising),
        Hex { x: -1, y: 3 }
    );
    assert_eq!(
        Hex { x: 0, y: 4 }.advance(true, Nav::Uprising),
        Hex { x: -1, y: 5 }
    );
    assert_eq!(
        Hex { x: 1, y: 1 }.advance(true, Nav::BlueRum),
        Hex { x: 1, y: 3 }
    );
    assert_eq!(
        Hex { x: -3, y: 5 }.advance(false, Nav::Uprising),
        Hex { x: -2, y: 6 }
    );
    assert_eq!(
        Hex { x: 2, y: 6 }.advance(false, Nav::BlueRum).port(false),
        Some(Role::Sailor)
    );
    assert_eq!(
        Hex { x: 0, y: 8 }.advance(false, Nav::Uprising).port(false),
        Some(Role::Leader)
    );
    assert!(!Hex { x: 0, y: 6 }.supplied());
    assert!(Hex { x: -1, y: 7 }.supplied());
}

#[test]
fn package_free_table_projects_chinese_phase_position_and_three_routes() {
    let schema: Value = serde_json::from_str(include_str!("../ui_schema.json")).unwrap();
    for long in [false, true] {
        let (board, _) = start(7, long, 3);
        let view = board.project(&viewer(&board, None));
        let public = &view.public_state;
        assert_eq!(public["phase_label"], schema["phase_labels"][&view.phase]);
        let summary = public["summary"].as_str().unwrap();
        assert!(!summary.is_empty());
        assert!(public.get("instruction").is_none());
        assert!(public.get("dialogue_history").is_none());
        assert_eq!(public["location"], board.position().name(long));
        let routes = public["routes"].as_array().unwrap();
        assert_eq!(routes.len(), 3);
        for (route, card) in routes
            .iter()
            .zip([Nav::RedRum, Nav::Uprising, Nav::BlueRum])
        {
            let dest = board.position().advance(long, card);
            assert_eq!(route["place"], dest.name(long));
            assert_eq!(route["hex"], json!([dest.x, dest.y]));
            assert!(route.get("point").is_none());
        }
    }
}

fn physical_ids(board: &Board) -> Vec<u8> {
    let mut ids: Vec<_> = board
        .deck
        .iter()
        .chain(&board.discard)
        .chain(&board.logbook)
        .chain(
            board
                .crew
                .iter()
                .flat_map(|p| p.resume.iter().chain(&p.hand.cards)),
        )
        .map(|c| c.0)
        .collect();
    ids.sort();
    ids
}

#[test]
fn all_sizes_and_routes_finish_on_fallback_with_all_cards_conserved() {
    let mut factions = BTreeSet::new();
    for n in 5..=11 {
        for long in [false, true].into_iter().filter(|long| !*long || n >= 7) {
            for seed in 1..=10 {
                let (mut board, mut rng) = start(n, long, seed);
                let expected = physical_ids(&board);
                for _ in 0..350 {
                    assert_eq!(physical_ids(&board), expected);
                    if board.stage == Stage::Over {
                        break;
                    }
                    let actor = board
                        .actor()
                        .or_else(|| (0..n).find(|&s| board.fallback(board.id(s)).is_some()))
                        .unwrap();
                    let cmd = board.fallback(board.id(actor)).unwrap();
                    assert_eq!(board.validate(board.id(actor), &cmd).unwrap(), actor);
                    board.apply(actor, &cmd, &mut rng, &mut Vec::new());
                }
                let result = board.victory().expect("超时动作必须能完局");
                let winning_team = board.winner.unwrap();
                let expected_winners: Vec<_> = board
                    .crew
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.role.team() == winning_team)
                    .map(|(s, _)| board.id(s).to_string())
                    .collect();
                assert_eq!(result.winner_ids, expected_winners);
                assert_eq!(result.winning_teams, [winning_team.asset()]);
                factions.insert(result.winning_teams[0].clone());
            }
        }
    }
    assert_eq!(factions.len(), 3);
}

#[test]
fn ballot_is_sealed_until_everyone_commits_and_ties_pass_to_eliminated_candidate() {
    let (mut board, mut rng) = start(6, false, 8);
    board.stage = Stage::Vote;
    board.captain = 0;
    board.crew[3].rest = true;
    let spectator = viewer(&board, None);
    let before = board.project(&spectator);
    let waiting = board.project(&viewer(&board, Some(4)));
    let payload = json!({"guns":1});
    assert!(
        board
            .validate(board.id(0), &action("pledge", payload.clone()))
            .is_err()
    );
    assert!(
        board
            .validate(board.id(1), &action("pledge", json!({"guns":4})))
            .is_err()
    );
    for s in 1..=3 {
        let events = submit(&mut board, &mut rng, s, "pledge", payload.clone());
        assert!(
            events
                .iter()
                .all(|e| matches!(e.visibility, VisibilityScope::Players { .. }))
        );
        assert_eq!(before, board.project(&spectator));
        assert_eq!(waiting, board.project(&viewer(&board, Some(4))));
        assert!(
            board
                .validate(board.id(s), &action("pledge", payload.clone()))
                .is_err()
        );
    }
    for s in 4..=5 {
        submit(&mut board, &mut rng, s, "pledge", json!({"guns":0}));
    }
    assert_eq!(board.stage, Stage::Count);
    assert_eq!(
        board.last_vote,
        vec![None, Some(1), Some(1), Some(1), Some(0), Some(0)]
    );
    assert!(board.project(&spectator).public_state["crew"][1]["guns"].is_null());
    submit(&mut board, &mut rng, 0, "tally", json!({}));
    assert_eq!(board.tied, vec![1, 2, 3]);
    choose(&mut board, &mut rng, 0, "strike", 1);
    assert_eq!(board.actor(), Some(1));
    choose(&mut board, &mut rng, 1, "strike", 2);
    assert_eq!(board.captain, 3);
    assert!(board.crew[3].rest);
    assert_eq!(board.supply(), 25);
    assert_eq!(board.stage, Stage::Mate);
}

fn preparing() -> (Board, TestRng) {
    let (mut board, rng) = start(7, true, 22);
    board.captain = 0;
    board.mate = Some(1);
    board.navigator = Some(2);
    board.stage = Stage::Prepare;
    (board, rng)
}
fn visible(events: &[NewEvent], viewer: &ViewerContext) -> Vec<GameEvent> {
    events
        .iter()
        .enumerate()
        .filter(|(_, e)| match &e.visibility {
            VisibilityScope::Public => true,
            VisibilityScope::Players { targets } => {
                viewer.access == ViewerAccess::Player && targets.contains(&viewer.viewer_id)
            }
            _ => false,
        })
        .map(|(i, e)| GameEvent {
            seq: 1 + i as u64,
            event_type: e.event_type.clone(),
            actor_id: e.actor_id.clone(),
            payload: e.payload.clone(),
            visibility: e.visibility.clone(),
            created_at_ms: 0,
        })
        .collect()
}

#[test]
fn sealed_logbook_and_motion_never_identify_the_other_players_card() {
    let (mut board, mut rng) = preparing();
    submit(&mut board, &mut rng, 0, "deal", json!({}));
    let ticket = board.crew[0].hand.ticket(0);
    let mate_ticket = board.crew[1].hand.ticket(0);
    let actor = viewer(&board, Some(0));
    let mate = viewer(&board, Some(1));
    let observer = viewer(&board, None);
    let hand = board.project(&actor);
    assert_eq!(hand.private_state["hand"][0]["card_id"], ticket);
    assert!(hand.private_state["hand"][0].get("asset").is_none());
    assert!(
        board
            .validate(board.id(0), &action("file", json!({"card_id":mate_ticket})))
            .is_err()
    );
    for other in [&mate, &observer] {
        assert!(
            !serde_json::to_string(&board.project(other))
                .unwrap()
                .contains(&ticket)
        );
    }
    let out = submit(&mut board, &mut rng, 0, "file", json!({"card_id":ticket}));
    for audience in [&actor, &mate, &observer] {
        let presentation = presentation::from_events(audience, &visible(&out, audience)).unwrap();
        let cue = &presentation.cues[0];
        assert_eq!(cue.face, Some(CardFace::Down));
        assert_eq!(cue.to, Some(BoardAnchor::pile("logbook")));
        if audience.viewer_id == actor.viewer_id {
            assert_eq!(cue.from, Some(BoardAnchor::instance(&ticket)));
        } else {
            assert_eq!(cue.from, Some(BoardAnchor::seat(board.id(0))));
            assert_eq!(cue.subject, Some(MotionSubject::asset("back", None)));
            assert!(
                !serde_json::to_string(&presentation)
                    .unwrap()
                    .contains(&ticket)
            );
        }
    }
    let public = board.project(&observer);
    assert_eq!(public.private_state, json!({}));
    assert!(public.allowed_actions.is_empty());
    assert!(
        !public
            .ui_directives
            .iter()
            .any(|d| matches!(d, UiDirective::SecretDrawer { .. }))
    );
    let delivered = submit(
        &mut board,
        &mut rng,
        1,
        "file",
        json!({"card_id":mate_ticket}),
    );
    let navigator = viewer(&board, Some(2));
    let private = board.project(&navigator).private_state;
    let own = private["hand"].as_array().unwrap();
    assert_eq!(own.len(), 2);
    for seat in 0..board.crew.len() {
        let view = board.project(&viewer(&board, Some(seat)));
        assert_eq!(view.private_state.get("hand").is_some(), seat == 2);
        if seat != 2 {
            for card in own {
                assert!(!json!(view).to_string().contains(card["card_id"].as_str().unwrap()));
            }
        }
    }
    for card in own {
        let id = card["card_id"].as_str().unwrap();
        assert_ne!(id, ticket);
        assert_ne!(id, mate_ticket);
        assert!(visible(&delivered, &navigator).iter().any(|e| {
            e.event_type == "navigation_received"
                && e.payload["card_ids"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(id))
        }));
        assert!(
            !serde_json::to_string(&board.project(&observer))
                .unwrap()
                .contains(id)
        );
    }
    let authorized = ViewerContext {
        access: ViewerAccess::AuthorizedReplay,
        ..observer
    };
    assert!(board.project(&authorized).allowed_actions.is_empty());
    assert_eq!(
        board.project(&authorized).private_state["cabins"]
            .as_array()
            .unwrap()
            .len(),
        7
    );
}

#[test]
fn denial_keeps_mate_allows_off_duty_replacement_and_randomizes_vacancies() {
    let (mut board, mut rng) = preparing();
    board.crew[2].role = Role::Leader;
    board.crew[3].rest = true;
    for seat in [0, 1] {
        if seat == 0 {
            submit(&mut board, &mut rng, 0, "deal", json!({}));
        }
        let ticket = board.crew[seat].hand.ticket(0);
        submit(
            &mut board,
            &mut rng,
            seat,
            "file",
            json!({"card_id":ticket}),
        );
    }
    submit(&mut board, &mut rng, 2, "jump", json!({}));
    assert_eq!(board.stage, Stage::Emergency);
    assert!(!board.crew[2].alive);
    assert_eq!(board.mate, Some(1));
    assert!(board.victory().is_none());
    choose(&mut board, &mut rng, 0, "appoint", 3);
    assert_eq!(board.stage, Stage::Prepare);
    for s in [0, 1] {
        if s == 0 {
            submit(&mut board, &mut rng, 0, "deal", json!({}));
        }
        let id = board.crew[s].hand.ticket(0);
        submit(&mut board, &mut rng, s, "file", json!({"card_id":id}));
    }
    for member in &mut board.crew[4..] {
        member.alive = false;
    }
    submit(&mut board, &mut rng, 3, "jump", json!({}));
    assert_eq!(board.stage, Stage::Prepare);
    let length = board.track.len();
    submit(&mut board, &mut rng, 0, "deal", json!({}));
    for s in [0, 1] {
        let card = board.crew[s].hand.ticket(0);
        submit(&mut board, &mut rng, s, "file", json!({"card_id":card}));
    }
    assert_eq!(board.track.len(), length + 1);
    assert!(board.crew[0].resume.len() == 1);
}

#[test]
fn rite_has_no_public_actor_and_does_not_expose_the_initial_cultist_as_a_missing_target() {
    let (mut board, mut rng) = start(11, true, 4);
    let lead = board.leader();
    let initial = board
        .crew
        .iter()
        .position(|p| p.role == Role::Cultist)
        .unwrap();
    let immune = board
        .crew
        .iter()
        .position(|p| p.role == Role::Sailor)
        .unwrap();
    board.crew[immune].examined = true;
    board.rituals = vec![Ritual::Conversion];
    board.stage = Stage::Uprising;
    let captain = board.captain;
    submit(&mut board, &mut rng, captain, "reveal_rite", json!({}));
    assert!(board.convertible().contains(&initial));
    assert!(!board.convertible().contains(&immune));
    let observer = viewer(&board, None);
    let ordinary = viewer(&board, Some(immune));
    let left = board.project(&observer);
    let first = board.project(&ordinary);
    assert!(left.active_speaker_id.is_none());
    let mut alternate = board.clone();
    let alternate_lead = alternate
        .crew
        .iter()
        .position(|p| p.role == Role::Pirate)
        .unwrap();
    alternate.crew[lead].role = Role::Pirate;
    alternate.crew[lead].original = Role::Pirate;
    alternate.crew[alternate_lead].role = Role::Leader;
    alternate.crew[alternate_lead].original = Role::Leader;
    assert_eq!(left, alternate.project(&observer));
    assert_eq!(first, alternate.project(&ordinary));
    choose(&mut board, &mut rng, lead, "convert", initial);
    assert_eq!(left, board.project(&observer));
    assert_eq!(first, board.project(&ordinary));
    let mut receipts = Vec::new();
    for s in 0..11 {
        if s != lead {
            receipts.extend(submit(&mut board, &mut rng, s, "close_eyes", json!({})));
        }
    }
    let assignment = receipts
        .iter()
        .find(|e| e.event_type == "role_converted")
        .unwrap();
    assert_eq!(
        assignment.visibility,
        VisibilityScope::Players {
            targets: vec![board.id(initial).into()]
        }
    );
    assert_eq!(
        assignment.payload["role"],
        board.project(&viewer(&board, Some(initial))).private_state["role"]
    );
    assert!(board.crew[initial].met_leader);
    assert_eq!(
        board.project(&viewer(&board, Some(initial))).private_state["leader"],
        board.id(lead)
    );
    assert!(board.crew[immune].notes.is_empty());
    assert!(
        board.crew[lead]
            .notes
            .iter()
            .any(|n| n.contains(board.name(initial)))
    );
}

#[test]
fn cult_stash_can_give_three_to_one_and_search_is_leader_only() {
    let (mut board, mut rng) = preparing();
    let lead = board.leader();
    for rite in [Ritual::Stash, Ritual::Search] {
        board.stage = Stage::Uprising;
        board.captain = 0;
        board.mate = Some(1);
        board.navigator = Some(2);
        board.rituals = vec![rite];
        submit(&mut board, &mut rng, 0, "reveal_rite", json!({}));
        let before = board.crew[lead].guns;
        for s in 0..7 {
            if s == lead && rite == Ritual::Stash {
                let id = board.id(lead).to_owned();
                submit(
                    &mut board,
                    &mut rng,
                    lead,
                    "allocate",
                    json!({"first":id,"second":id,"third":id}),
                );
            } else {
                submit(&mut board, &mut rng, s, "close_eyes", json!({}));
            }
        }
        if rite == Ritual::Stash {
            assert_eq!(board.crew[lead].guns, before + 3);
        } else {
            assert!(
                board.crew[lead]
                    .notes
                    .iter()
                    .any(|v| v.contains("教团搜查"))
            );
            assert!(
                board
                    .crew
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != lead)
                    .all(|(_, p)| p.notes.is_empty())
            );
        }
    }
}

#[test]
fn map_actions_precede_card_effects_and_fed_leader_wins_with_offboard_allies() {
    for (hex, site) in [
        (Hex { x: -2, y: 4 }, Site::Search),
        (Hex { x: 1, y: 7 }, Site::Flog),
        (Hex { x: 0, y: 6 }, Site::Silence),
        (Hex { x: 0, y: 10 }, Site::Feed),
    ] {
        let (mut board, mut rng) = preparing();
        board.track.push(hex);
        board.stage = Stage::Map;
        board.sailed = Some(Card(9));
        let target = 1;
        board.crew[target].role = Role::Leader;
        board.crew[target].original = Role::Leader;
        board.crew[6].role = Role::Cultist;
        board.crew[6].alive = false;
        assert!(
            board
                .validate(
                    board.id(0),
                    &action("choose_crew", json!({"target_id":board.id(0)}))
                )
                .is_err()
        );
        choose(&mut board, &mut rng, 0, "choose_crew", target);
        match site {
            Site::Search => {
                assert!(board.crew[target].examined);
                assert!(board.crew[0].notes[0].contains("邪教领袖"));
                assert!(board.crew[2].notes.is_empty());
            }
            Site::Flog => {
                assert!(board.crew[target].examined);
                assert_ne!(board.crew[target].exclusions[0], Role::Leader);
            }
            Site::Silence => {
                assert!(board.crew[target].mute);
            }
            Site::Feed => {
                let won = board.victory().unwrap();
                assert!(won.winner_ids.contains(&board.id(6).into()));
                assert!(won.winner_ids.contains(&board.id(target).into()));
                continue;
            }
        }
        assert_eq!(board.stage, Stage::Uprising);
    }
}

fn with_job(job: Job, stage: Stage) -> (Board, TestRng) {
    let (mut board, rng) = preparing();
    board.stage = stage;
    board.crew[3].job = job;
    (board, rng)
}
fn activate(board: &mut Board, rng: &mut TestRng) {
    submit(board, rng, 3, "activate", json!({}));
}
fn targets(board: &mut Board, rng: &mut TestRng, who: &[Seat]) {
    for &s in who {
        choose(board, rng, 3, "skill_target", s);
    }
}

#[test]
fn officers_and_before_draw_characters_use_their_printed_timing() {
    let (mut b, mut r) = with_job(Job::Advisor, Stage::Mate);
    b.mate = None;
    b.navigator = None;
    activate(&mut b, &mut r);
    assert_eq!(b.actor(), Some(3));
    choose(&mut b, &mut r, 3, "appoint", 2);
    assert_eq!(b.actor(), Some(0));
    let (mut b, mut r) = with_job(Job::Apothecary, Stage::Mate);
    b.crew[5].rest = true;
    activate(&mut b, &mut r);
    targets(&mut b, &mut r, &[5, 4]);
    assert!(b.crew[4].rest && !b.crew[5].rest);
    for job in [Job::Smuggler, Job::Archivist] {
        let (mut b, mut r) = with_job(job, Stage::Prepare);
        activate(&mut b, &mut r);
        targets(&mut b, &mut r, &[0]);
        submit(&mut b, &mut r, 0, "deal", json!({}));
        if job == Job::Smuggler {
            assert_eq!(b.crew[0].hand.cards.len(), 3);
        } else {
            let old = b.crew[0].hand.ticket(0);
            submit(&mut b, &mut r, 0, "redraw", json!({}));
            assert_ne!(b.crew[0].hand.ticket(0), old);
            assert_eq!(b.discard.len(), 2);
            assert!(b.powers.redraw.is_none());
        }
    }
    let (mut b, mut r) = with_job(Job::Seaman, Stage::Prepare);
    activate(&mut b, &mut r);
    assert_eq!((b.mate, b.navigator), (Some(2), Some(1)));
    let (mut b, mut r) = with_job(Job::Cook, Stage::Rally);
    b.crew[1].mute = true;
    b.crew[2].resume.push(Card(0));
    activate(&mut b, &mut r);
    assert_eq!(b.captain, 3);
    assert!(b.mate.is_none() && b.navigator.is_none());
}

#[test]
fn appointment_characters_change_only_the_next_mutiny() {
    let (mut b, mut r) = with_job(Job::Collector, Stage::Rally);
    b.crew[1].guns = 1;
    activate(&mut b, &mut r);
    targets(&mut b, &mut r, &[1]);
    assert!(matches!(b.interrupt, Some(Interrupt::Debt { payer: 1 })));
    choose(&mut b, &mut r, 1, "pay_debt", 2);
    assert_eq!((b.crew[1].guns, b.crew[2].guns), (0, 4));
    for job in [Job::Agitator, Job::Minstrel] {
        let (mut b, mut r) = with_job(job, Stage::Rally);
        activate(&mut b, &mut r);
        targets(&mut b, &mut r, &[1, 2]);
        submit(&mut b, &mut r, 0, "call_vote", json!({}));
        assert!(
            b.validate(b.id(1), &action("pledge", json!({"guns":0})))
                .is_err()
        );
        assert_eq!(
            b.validate(b.id(1), &action("pledge", json!({"guns":1})))
                .is_ok(),
            job == Job::Agitator
        );
    }
    let (mut b, mut r) = with_job(Job::Balancer, Stage::Rally);
    activate(&mut b, &mut r);
    submit(&mut b, &mut r, 0, "call_vote", json!({}));
    assert_eq!(b.threshold(), 1);
    assert!(
        b.validate(b.id(6), &action("pledge", json!({"guns":2})))
            .is_err()
    );
}

fn counted(job: Job, pledges: [u8; 6]) -> (Board, TestRng) {
    let (mut b, mut r) = with_job(job, Stage::Vote);
    for (index, n) in pledges.into_iter().enumerate() {
        submit(&mut b, &mut r, index + 1, "pledge", json!({"guns":n}));
    }
    (b, r)
}

#[test]
fn ballot_history_separates_shown_stakes_points_and_preserves_the_old_crew() {
    let (mut b, mut rng) = counted(Job::Troublemaker, [2, 2, 0, 0, 0, 0]);
    let observer = viewer(&b, None);
    let history = |board: &Board| board.project(&observer).public_state["round_history"].clone();
    let before = history(&b);
    assert_eq!(before[0]["ballot"]["total"], 4);
    activate(&mut b, &mut rng);
    targets(&mut b, &mut rng, &[2]);
    let live = history(&b);
    assert_eq!(live[0]["ballot"]["points"][2], 4);
    assert_eq!(live[0]["ballot"]["total"], 6);
    assert_eq!(live[0]["ballot"]["threshold"], 3);
    assert!(live[0]["ballot"]["winner"].is_null());
    submit(&mut b, &mut rng, 0, "tally", json!({}));
    let log = history(&Board::decode(b.encode().unwrap()).unwrap());
    assert_eq!(log[0]["captain"], 0);
    assert_eq!(log[0]["mate"], 1);
    assert_eq!(log[0]["navigator"], 2);
    assert_eq!(log[0]["ballot"]["winner"], 2);
    assert_eq!(log[0]["ballot"]["shown"][2], 2);
    assert_eq!(log[0]["ballot"]["stakes"][2], 2);
    assert_eq!(log[0]["ballot"]["points"][2], 4);
    assert_eq!(log[1]["captain"], 2);
    assert!(log[1]["ballot"].is_null());

    let (mut b, mut rng) = counted(Job::Peacemaker, [2, 1, 0, 0, 0, 0]);
    activate(&mut b, &mut rng);
    targets(&mut b, &mut rng, &[1]);
    submit(&mut b, &mut rng, 0, "tally", json!({}));
    let log = history(&b);
    let result = &log[0]["ballot"];
    assert_eq!(result["status"], "哗变未成");
    assert_eq!(result["shown"][1], 2);
    assert!(result["stakes"][1].is_null());
    assert_eq!(result["points"][1], 0);
    assert_eq!(result["total"], 1);
}

#[test]
fn tally_tracks_instigator_threshold_and_each_tie_break() {
    let (mut b, mut rng) = counted(Job::Instigator, [1, 0, 0, 0, 0, 0]);
    activate(&mut b, &mut rng);
    targets(&mut b, &mut rng, &[1]);
    submit(&mut b, &mut rng, 1, "add_all", json!({}));
    let log = json!(b.rounds);
    assert_eq!(log[0]["ballot"]["shown"][1], 1);
    assert_eq!(log[0]["ballot"]["stakes"][1], 3);
    let (mut b, mut rng) = counted(Job::Firebrand, [1, 1, 1, 0, 0, 0]);
    activate(&mut b, &mut rng);
    submit(&mut b, &mut rng, 0, "tally", json!({}));
    let log = json!(b.rounds);
    assert_eq!(log[0]["ballot"]["threshold"], 2);
    assert_eq!(log[0]["ballot"]["tied"], json!([1, 2, 3]));
    choose(&mut b, &mut rng, 0, "strike", 2);
    assert_eq!(json!(b.rounds)[0]["ballot"]["tied"], json!([1, 3]));
    choose(&mut b, &mut rng, 2, "strike", 1);
    assert_eq!(json!(b.rounds)[0]["ballot"]["winner"], 3);
}

#[test]
fn journal_survives_rolling_logs_and_excludes_private_notes_and_sealed_ballots() {
    let (mut b, mut rng) = start(11, true, 93);
    let observer = viewer(&b, None);
    for round in 1..=2 {
        let c = b.captain;
        submit(&mut b, &mut rng, c, "open_council", json!({}));
        for s in 0..11 {
            submit(
                &mut b,
                &mut rng,
                s,
                "speak",
                json!({"content":format!("发言{round}-{s}")}),
            );
        }
        for i in 0..12 {
            b.tell(&mut vec![], format!("公开记录{round}-{i}"));
        }
        if round == 1 {
            b.next_round(0);
        }
    }
    b.remember(0, "不可公开的私密查验".into(), &mut vec![]);
    b.stage = Stage::Rally;
    submit(&mut b, &mut rng, 0, "call_vote", json!({}));
    let before = b.project(&observer);
    submit(&mut b, &mut rng, 1, "pledge", json!({"guns":0}));
    assert_eq!(b.project(&viewer(&b, Some(1))).private_state["pledge"], 0);
    assert_eq!(before, b.project(&observer));
    let log = &before.public_state["round_history"];
    assert!(log[0]["news"].to_string().contains("公开记录1-0"));
    assert_eq!(log[0]["speech"][0], json!([0, "发言1-0"]));
    assert_eq!(log[1]["speech"][10], json!([10, "发言2-10"]));
    assert!(log[1]["ballot"].is_null());
    assert!(!log.to_string().contains("不可公开"));
}

#[test]
fn long_debates_keep_recent_complete_lines_and_round_facts() {
    let (mut b, _) = start(11, true, 3);
    let text = "航".repeat(320);
    for i in 0..12 {
        for s in 0..11 {
            b.record_speech(s, &text);
        }
        b.next_round(i % 11);
    }
    let log = json!(b.rounds);
    assert_eq!(log[0]["omitted"], 11);
    assert!(!log[0]["news"].as_array().unwrap().is_empty());
    assert_eq!(log[11]["speech"][10], json!([10, text]));
    assert_eq!(log[12]["round"], 13);
}

#[test]
fn chart_preview_matches_all_cards_and_special_destinations() {
    let (mut b, _) = preparing();
    b.stage = Stage::Steer;
    let observer = viewer(&b, None);
    for long in [false, true] {
        b.long = long;
        b.track.push(Hex {
            x: 0,
            y: if long { 4 } else { 2 },
        });
        let public = b.project(&observer).public_state;
        assert_eq!(public["routes"][0]["hex"], public["routes"][1]["hex"]);
        assert!(public["routes"][0]["site_effect"].is_string() || long);
        for (index, nav) in Nav::ALL.into_iter().enumerate() {
            let rule = &public["navigation_rules"][index];
            let route = public["routes"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["direction"] == rule["direction"])
                .unwrap();
            let dest = b.position().advance(long, nav);
            assert_eq!(route["hex"], json!([dest.x, dest.y]));
            assert_eq!(rule["effect"], nav.effect());
        }
        b.track.push(Hex {
            x: 0,
            y: if long { 10 } else { 8 },
        });
        let public = b.project(&observer).public_state;
        assert_eq!(public["routes"][1]["port"], "教团");
        assert_eq!(public["routes"][0]["port"], "海盗");
        assert_eq!(public["routes"][2]["port"], "水手");
        b.track.push(Hex { x: 1, y: 5 });
        assert_eq!(
            b.project(&observer).public_state["routes"][1]["supply"] == true,
            long
        );
    }
}

#[test]
fn revealed_ballot_characters_change_tallies_and_refund_only_physical_tokens() {
    let (mut b, mut r) = counted(Job::Firebrand, [1, 1, 0, 0, 0, 0]);
    activate(&mut b, &mut r);
    assert_eq!(b.threshold(), 2);
    let (mut b, mut r) = counted(Job::Peacemaker, [2, 1, 0, 0, 0, 0]);
    activate(&mut b, &mut r);
    targets(&mut b, &mut r, &[1]);
    assert_eq!(b.crew[1].guns, 3);
    submit(&mut b, &mut r, 0, "tally", json!({}));
    assert_eq!(b.stage, Stage::Prepare);
    let (mut b, mut r) = counted(Job::Troublemaker, [2, 2, 0, 0, 0, 0]);
    activate(&mut b, &mut r);
    targets(&mut b, &mut r, &[2]);
    submit(&mut b, &mut r, 0, "tally", json!({}));
    assert_eq!(b.captain, 2);
    assert_eq!(b.crew[2].guns, 1);
    let (mut b, mut r) = counted(Job::Strategist, [2, 0, 1, 0, 0, 0]);
    activate(&mut b, &mut r);
    submit(&mut b, &mut r, 0, "tally", json!({}));
    assert_eq!(b.captain, 1);
    assert_eq!(b.crew[3].guns, 3);
    for accept in [false, true] {
        let (mut b, mut r) = counted(Job::Instigator, [0, 0, 0, 0, 0, 0]);
        activate(&mut b, &mut r);
        targets(&mut b, &mut r, &[1]);
        submit(
            &mut b,
            &mut r,
            1,
            if accept { "add_all" } else { "decline_all" },
            json!({}),
        );
        submit(&mut b, &mut r, 0, "tally", json!({}));
        assert_eq!(b.crew[3].shown, accept);
        assert_eq!(b.captain, if accept { 1 } else { 0 });
    }
}

#[test]
fn untimed_characters_and_yellow_navigation_apply_their_costs() {
    let (mut b, mut r) = with_job(Job::Gunsmith, Stage::Rally);
    activate(&mut b, &mut r);
    assert_eq!(b.crew[3].guns, 2);
    submit(&mut b, &mut r, 0, "call_vote", json!({}));
    for s in 1..7 {
        submit(
            &mut b,
            &mut r,
            s,
            "pledge",
            json!({"guns":if s==3{2}else if s==2{1}else{0}}),
        );
    }
    submit(&mut b, &mut r, 0, "tally", json!({}));
    assert_eq!(b.crew[3].guns, 1);
    let (mut b, mut r) = with_job(Job::Mentor, Stage::Rally);
    b.crew[2].shown = true;
    b.crew[2].known_job = true;
    b.passed.push(2);
    activate(&mut b, &mut r);
    targets(&mut b, &mut r, &[2]);
    assert!(!b.crew[2].shown && b.crew[2].known_job);
    assert!(!b.passed.contains(&2));
    let (mut b, mut r) = with_job(Job::Lookout, Stage::Rally);
    let top = *b.deck.last().unwrap();
    activate(&mut b, &mut r);
    assert_eq!(
        b.project(&viewer(&b, Some(3))).private_state["top"],
        top.kind().name()
    );
    assert!(b.project(&viewer(&b, None)).private_state["top"].is_null());
    submit(&mut b, &mut r, 3, "discard_top", json!({}));
    assert_eq!(b.discard.last(), Some(&top));
    let (mut b, mut r) = with_job(Job::Thief, Stage::Rally);
    activate(&mut b, &mut r);
    targets(&mut b, &mut r, &[2]);
    assert_eq!((b.crew[2].guns, b.crew[3].guns), (2, 4));
    let (mut b, mut r) = with_job(Job::Gunner, Stage::Rally);
    activate(&mut b, &mut r);
    assert_eq!(b.crew[3].guns, 5);
    let (mut b, mut r) = with_job(Job::Witch, Stage::Uprising);
    activate(&mut b, &mut r);
    targets(&mut b, &mut r, &[1, 2, 0]);
    assert_eq!((b.crew[1].guns, b.crew[2].guns, b.crew[0].guns), (2, 2, 5));
}

#[test]
fn council_returns_to_its_decision_and_muted_seats_can_only_pass() {
    let (mut b, mut r) = preparing();
    b.stage = Stage::Mate;
    b.mate = None;
    b.navigator = None;
    b.crew[3].mute = true;
    submit(&mut b, &mut r, 0, "open_council", json!({}));
    assert!(
        b.validate(b.id(3), &action("speak", json!({"content":"我来发言"})))
            .is_err()
    );
    let speaker_view = b.project(&viewer(&b, Some(1)));
    let speak_action = speaker_view
        .allowed_actions
        .iter()
        .find(|a| a.action_type == "speak")
        .expect("议事阶段未禁言席位应可公开发言");
    assert_eq!(speak_action.payload_schema["x-channel"], json!("turn"));
    for seat in 0..7 {
        if seat == 1 {
            let events = submit(
                &mut b,
                &mut r,
                seat,
                "speak",
                json!({"content":"建议让上一轮的观察者担任中尉。"}),
            );
            assert!(events.iter().any(|e| {
                e.event_type == "player_spoke"
                    && e.visibility == VisibilityScope::Public
                    && e.actor_id.as_deref() == Some(b.id(1))
                    && e.payload["content"] == json!("建议让上一轮的观察者担任中尉。")
            }));
        } else {
            submit(&mut b, &mut r, seat, "pass_speech", json!({}));
        }
    }
    assert_eq!(b.stage, Stage::Mate);
    assert_eq!(b.actor(), Some(0));
    assert!(
        b.validate(b.id(0), &action("open_council", json!({})))
            .is_err()
    );
    assert!(!b.log.iter().any(|line| line.contains("上一轮的观察者")));
    assert!(
        b.dialogue
            .iter()
            .any(|line| line.contains("上一轮的观察者"))
    );
    let public = b.project(&viewer(&b, None)).public_state;
    assert!(
        !public["action_history"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str().unwrap_or("").contains("上一轮的观察者"))
    );
    assert!(
        public["dialogue_history"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str().unwrap_or("").contains("上一轮的观察者"))
    );
}

fn steer_with(board: &mut Board, rng: &mut TestRng, kind: Nav) {
    let index = board.deck.iter().position(|c| c.kind() == kind).unwrap();
    let card = board.deck.remove(index);
    let nav = board.navigator.unwrap();
    board.hand_to(nav, vec![card], &mut Vec::new());
    board.stage = Stage::Steer;
    let ticket = board.crew[nav].hand.ticket(0);
    submit(board, rng, nav, "steer", json!({"card_id":ticket}));
}

#[test]
fn navigation_symbols_pay_change_captain_and_keep_observations_private() {
    for kind in Nav::ALL {
        let (mut board, mut rng) = preparing();
        let id = board.id(3).to_owned();
        board.crew[1].mute = true;
        board.crew[2].resume.push(board.deck.pop().unwrap());
        if kind == Nav::Mermaid {
            board.discard.extend(board.deck.drain(..3));
        }
        steer_with(&mut board, &mut rng, kind);
        assert_eq!(board.crew[0].resume.last().unwrap().kind(), kind);
        match kind {
            Nav::Armed => assert_eq!(board.crew[2].guns, 4),
            Nav::Disarmed => assert_eq!(board.crew[2].guns, 2),
            Nav::RedRum | Nav::BlueRum => assert_eq!(board.captain, 3),
            Nav::Uprising => {
                assert_eq!(board.stage, Stage::Uprising);
                submit(&mut board, &mut rng, 0, "reveal_rite", json!({}));
                assert_eq!((board.rituals.len(), board.revealed.len()), (4, 1));
                continue;
            }
            Nav::Telescope | Nav::Mermaid => {
                assert_eq!(board.stage, Stage::Recipient);
                let events = submit(
                    &mut board,
                    &mut rng,
                    0,
                    "choose_crew",
                    json!({"target_id":id}),
                );
                let note = board.crew[3].notes.last().unwrap();
                assert!(note.starts_with(if kind == Nav::Mermaid {
                    "美人鱼"
                } else {
                    "望远镜"
                }));
                let spectator = viewer(&board, None);
                assert!(
                    visible(&events, &spectator)
                        .iter()
                        .all(|e| e.event_type != "private_note")
                );
                assert!(
                    !serde_json::to_string(&board.project(&viewer(&board, Some(0))))
                        .unwrap()
                        .contains(note)
                );
                assert!(
                    serde_json::to_string(&board.project(&viewer(&board, Some(3))))
                        .unwrap()
                        .contains(note)
                );
                if kind == Nav::Telescope {
                    let top = *board.deck.last().unwrap();
                    let private = board.project(&viewer(&board, Some(3))).private_state;
                    assert_eq!(private["top"], top.kind().name());
                    submit(&mut board, &mut rng, 3, "discard_top", json!({}));
                    assert_eq!(board.discard.last(), Some(&top));
                } else {
                    assert_eq!(note.split('、').count(), 3);
                }
            }
        }
        assert_eq!(board.stage, Stage::Mate);
    }
}

#[test]
fn supply_line_and_off_duty_follow_the_printed_player_thresholds() {
    for n in 5..=11 {
        let (mut board, mut rng) = start(n, n >= 7, 33);
        board.captain = 0;
        board.mate = Some(1);
        board.navigator = Some(2);
        board.crew[0].guns = 1;
        board.crew[1].guns = 4;
        board.crew[4].guns = 0;
        board.crew[4].alive = false;
        if board.long {
            board.track.push(Hex { x: 1, y: 5 });
        }
        steer_with(&mut board, &mut rng, Nav::Disarmed);
        assert_eq!(board.crew[0].guns, if n >= 7 { 3 } else { 1 });
        assert_eq!(board.crew[1].guns, 4);
        assert_eq!(board.crew[2].guns, 2);
        assert_eq!(board.crew[4].guns, 0);
        assert_eq!(board.crew[0].rest, n >= 9);
        assert_eq!(board.crew[1].rest, n >= 7);
        assert!(board.crew[2].rest);
    }
}
#[test]
fn every_port_ends_immediately_and_shows_the_same_winners_to_every_seat() {
    for long in [false, true] {
        for (card, team) in [(Card(4), Role::Pirate), (Card(9), Role::Leader), (Card(19), Role::Sailor)] {
            let (mut board, mut rng) = start(7, long, 22);
            board.track.push(Hex { x: 0, y: if long { 10 } else { 8 } });
            board.navigator = Some(2);
            board.stage = Stage::Steer;
            let index = board.deck.iter().position(|c| *c == card).unwrap();
            board.deck.remove(index);
            board.hand_to(2, vec![card], &mut Vec::new());
            let id = board.crew[2].hand.ticket(0);
            submit(&mut board, &mut rng, 2, "steer", json!({"card_id":id}));
            assert_eq!(board.stage, Stage::Over);
            assert_eq!(board.winner, Some(team));
            assert!(board.revealed.is_empty());
            let expected: Vec<_> = (0..board.crew.len()).filter(|&i| board.crew[i].role.team() == team)
                .map(|i| board.id(i)).collect();
            for seat in (0..board.crew.len()).map(Some).chain([None]) {
                let projected = board.project(&viewer(&board, seat));
                assert_eq!(projected.public_state["result"]["winner_ids"], json!(expected));
                assert!(projected.allowed_actions.is_empty());
                assert!(projected.private_state.get("hand").is_none());
            }
        }
    }
}
