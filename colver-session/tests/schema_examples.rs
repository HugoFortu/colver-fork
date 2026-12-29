//! Les exemples JSON de référence de `schema/` sont la forme exacte du schéma :
//! chaque exemple se lit dans le type Rust et se réécrit à l'identique.

use colver_session::legacy::LegacyAction;
use colver_session::{
    Action, Announcement, Audience, Card, CoincheLevel, Contract, ErrorCode, Event, EventRecord, Match,
    Operation, Phase, PlayerView, SessionError, Seat, Suit, Team, Trump, TrustedSnapshot,
    SCHEMA_VERSION,
};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

const ACTIONS: &str = include_str!("../schema/v1/actions.json");
const ERRORS: &str = include_str!("../schema/v1/errors.json");
const CARDS: &str = include_str!("../schema/v1/cards.json");
const VOCABULARY: &str = include_str!("../schema/v1/vocabulary.json");
const VIEW: &str = include_str!("../schema/v1/view.json");
const EVENTS: &str = include_str!("../schema/v1/events.json");
const SNAPSHOT: &str = include_str!("../schema/v1/snapshot.json");
const OPERATIONS: &str = include_str!("../schema/v1/operations.json");

fn load(text: &str) -> Value {
    let doc: Value = serde_json::from_str(text).expect("JSON valide");
    assert_eq!(doc["schema_version"], SCHEMA_VERSION, "version du schéma");
    doc
}

/// Lit `value` dans `T`, le réécrit, et vérifie qu'on retrouve exactement `value`.
fn round_trip<T: Serialize + DeserializeOwned>(value: &Value) -> T {
    let parsed: T = serde_json::from_value(value.clone())
        .unwrap_or_else(|e| panic!("{value} ne se lit pas : {e}"));
    let written = serde_json::to_value(&parsed).expect("sérialisation");
    assert_eq!(&written, value, "round-trip");
    // Et dans l'autre sens, depuis le texte.
    let text = serde_json::to_string(&parsed).unwrap();
    let again: T = serde_json::from_str(&text).unwrap();
    assert_eq!(serde_json::to_value(&again).unwrap(), written);
    parsed
}

fn list<T: Serialize + DeserializeOwned>(doc: &Value, key: &str) -> Vec<T> {
    doc[key]
        .as_array()
        .unwrap_or_else(|| panic!("liste {key}"))
        .iter()
        .map(round_trip)
        .collect()
}

#[test]
fn action_examples_round_trip_and_cover_every_shape() {
    let doc = load(ACTIONS);
    let actions: Vec<Action> = list(&doc, "examples");

    let has = |pred: &dyn Fn(&Action) -> bool| actions.iter().any(pred);
    assert!(has(&|a| matches!(a, Action::Pass)));
    assert!(has(&|a| matches!(a, Action::Coinche)));
    assert!(has(&|a| matches!(a, Action::Surcoinche)));
    assert!(has(&|a| matches!(a, Action::PlayCard { .. })));
    assert!(has(&|a| matches!(a, Action::Bid { contract: Contract::Points { .. } })));
    assert!(has(&|a| matches!(a, Action::Bid { contract: Contract::Capot { .. } })));
    assert!(has(&|a| matches!(a, Action::Bid { contract: Contract::Generale { .. } })));
    assert!(has(&|a| matches!(a, Action::Announce { announcement: Announcement::Run { .. } })));
    assert!(has(&|a| matches!(a, Action::Announce { announcement: Announcement::Square { .. } })));
    assert!(has(&|a| matches!(a, Action::NoAnnouncement)));
    assert!(has(&|a| matches!(a, Action::Take)));
    assert!(has(&|a| matches!(a, Action::ChooseTrump { .. })));
}

#[test]
fn every_engine_action_round_trips_through_json() {
    for index in 0..43u8 {
        let action = Action::from_legacy(LegacyAction::Bid(index)).unwrap();
        let json = serde_json::to_value(action).unwrap();
        assert_eq!(round_trip::<Action>(&json), action);
    }
    for index in 0..32u8 {
        let action = Action::from_legacy(LegacyAction::Card(index)).unwrap();
        let json = serde_json::to_value(action).unwrap();
        assert_eq!(round_trip::<Action>(&json), action);
    }
}

#[test]
fn error_examples_cover_every_code() {
    let doc = load(ERRORS);
    let errors: Vec<SessionError> = list(&doc, "examples");
    let codes: Vec<ErrorCode> = errors.iter().map(|e| e.code).collect();
    assert_eq!(codes, ErrorCode::ALL);
    for error in &errors {
        assert_eq!(*error, SessionError::new(error.code), "message fixé par le code");
        assert_eq!(serde_json::to_value(error.code).unwrap(), error.code.as_str());
    }
}

#[test]
fn card_list_matches_engine_order() {
    let doc = load(CARDS);
    let cards: Vec<Card> = list(&doc, "cards");
    assert_eq!(cards, Card::all().collect::<Vec<_>>());
    for (index, card) in cards.iter().enumerate() {
        assert_eq!(card.index() as usize, index);
    }
}

#[test]
fn vocabulary_lists_every_value_in_order() {
    let doc = load(VOCABULARY);
    assert_eq!(list::<Seat>(&doc, "seats"), Seat::ALL);
    assert_eq!(list::<Team>(&doc, "teams"), Team::ALL);
    assert_eq!(list::<Suit>(&doc, "suits"), Suit::ALL);
    assert_eq!(list::<Trump>(&doc, "trumps"), Trump::ALL);
    assert_eq!(list::<Phase>(&doc, "phases"), Phase::ALL);
    assert_eq!(
        list::<CoincheLevel>(&doc, "coinche_levels"),
        [CoincheLevel::None, CoincheLevel::Coinche, CoincheLevel::Surcoinche]
    );
}

#[test]
fn view_example_round_trips() {
    let doc = load(VIEW);
    let views: Vec<PlayerView> = list(&doc, "examples");
    assert!(!views.is_empty());
    for view in &views {
        assert_eq!(view.schema_version, SCHEMA_VERSION);
    }
}

#[test]
fn event_examples_round_trip_and_cover_every_event() {
    let doc = load(EVENTS);
    let records: Vec<EventRecord> = list(&doc, "examples");
    let has = |pred: &dyn Fn(&EventRecord) -> bool| records.iter().any(pred);
    assert!(has(&|r| matches!(r.event, Event::DealStarted { turned_card: None, .. })));
    assert!(has(&|r| matches!(r.event, Event::DealStarted { turned_card: Some(_), .. })));
    assert!(has(&|r| matches!(r.event, Event::HandDealt { .. })));
    assert!(has(&|r| matches!(r.event, Event::PlayerActed { .. })));
    assert!(has(&|r| matches!(r.event, Event::ContractSet { .. })));
    assert!(has(&|r| matches!(r.event, Event::Belote { .. })));
    assert!(has(&|r| matches!(r.event, Event::TrickWon { .. })));
    assert!(has(&|r| matches!(r.event, Event::DealEnded { .. })));
    assert!(has(&|r| matches!(r.event, Event::MatchEnded { .. })));
    assert!(has(&|r| matches!(r.event, Event::AnnouncementProposed { .. })));
    assert!(has(&|r| matches!(r.event, Event::AnnouncementDeclared { .. })));
    assert!(has(&|r| matches!(r.event, Event::AnnouncementsResolved { .. })));
    for record in &records {
        // Privés, et seulement eux : la main, les annonces proposées, et l'action d'une
        // déclaration (les autres n'en reçoivent que la nature).
        let private = matches!(record.audience, Audience::Seat(_));
        let secret = match &record.event {
            Event::HandDealt { .. } | Event::AnnouncementProposed { .. } => true,
            Event::PlayerActed { action, .. } => action.is_declaration(),
            _ => false,
        };
        assert_eq!(private, secret, "{record:?}");
    }
}

#[test]
fn malformed_json_is_rejected() {
    for bad in [
        r#"{"type":"play_card","card":"jh"}"#,
        r#"{"type":"play_card","card":"1H"}"#,
        r#"{"type":"play_card"}"#,
        r#"{"type":"play_card","card":11}"#,
        r#"{"type":"bid","contract":{"kind":"points","trump":"hearts"}}"#,
        r#"{"type":"bid","contract":{"kind":"points","value":100,"trump":"red"}}"#,
        r#"{"type":"bid","contract":{"kind":"points","value":-10,"trump":"hearts"}}"#,
        r#"{"type":"bid","contract":{"kind":"slam","trump":"hearts"}}"#,
        r#"{"type":"bid"}"#,
        r#"{"type":"fold"}"#,
        r#"{"card":"JH"}"#,
        r#""pass""#,
        r#"3"#,
    ] {
        assert!(serde_json::from_str::<Action>(bad).is_err(), "{bad} ne doit pas être accepté");
    }
    assert!(serde_json::from_str::<Seat>(r#""North""#).is_err());
    assert!(serde_json::from_str::<Seat>("0").is_err());
    assert!(serde_json::from_str::<ErrorCode>(r#""not_your_turn""#).is_err());
}

#[test]
fn snapshot_example_round_trips_and_restores() {
    let doc = load(SNAPSHOT);
    let snapshots: Vec<TrustedSnapshot> = list(&doc, "examples");
    for snapshot in &snapshots {
        let m = Match::restore(snapshot).expect("l'exemple de snapshot se restaure");
        assert_eq!(&m.snapshot(), snapshot);
    }
}

#[test]
fn operation_examples_round_trip_and_cover_every_operation() {
    let doc = load(OPERATIONS);
    let ops: Vec<Operation> = list(&doc, "examples");
    assert!(ops.iter().any(|o| matches!(o, Operation::Action { .. })));
    assert!(ops.iter().any(|o| matches!(o, Operation::StartNextDeal)));
}
