use anyhow::{anyhow, bail};
use mousecurve_core::config::{Config, MouseIdentity};
use mousecurve_core::engine::{Applied, Mouse, MouseId, NotAtSeat};
use mousecurve_core::notices::Notices;
use mousecurve_core::status::Status;
use std::fs;

const CONNECTED: &str = "Mouse: Acceleration enabled";

fn mouse(connection: u16, problem: Option<&str>) -> Mouse {
    let identity = MouseIdentity { name: "Mouse".to_owned(), vendor: 0x046d, product: 1 };
    Mouse { device: format!("0003:046D:0001.{connection:04X}"), identity, problem: problem.map(str::to_owned) }
}

fn applied(active: bool) -> anyhow::Result<Applied> {
    Ok(Applied { active, disabled: vec![] })
}

fn status(mice: Vec<Mouse>) -> Status {
    Status::new(Ok(Config::default()), mice, applied(true), true)
}

fn switched(active: bool, enabled: bool) -> Status {
    let mouse = mouse(1, None);
    let disabled = if enabled { vec![] } else { vec![MouseId::from(&mouse.identity)] };
    Status::new(Ok(Config::default()), vec![mouse], Ok(Applied { active, disabled }), true)
}

fn shown(notices: &mut Notices, status: &Status) -> Vec<String> {
    let mut texts = Vec::new();
    notices
        .show_new(status, |notice| {
            texts.push(format!("{}: {}", notice.title, notice.body));
            Ok(())
        })
        .unwrap();
    texts
}

fn running() -> Notices {
    let mut notices = Notices::default();
    assert!(shown(&mut notices, &status(vec![])).is_empty());
    notices
}

#[test]
fn every_connection_shows_once() {
    let mut notices = running();
    for connection in 1..=2 {
        let connected = status(vec![mouse(connection, None)]);
        assert_eq!(shown(&mut notices, &connected), [CONNECTED]);
        assert!(shown(&mut notices, &connected).is_empty());
    }
}

#[test]
fn the_first_mouse_shows_although_no_engine_answered_before() {
    let mut notices = Notices::default();
    let none = Status::new(Ok(Config::default()), vec![], Err(anyhow!("no maps")), true);
    assert!(shown(&mut notices, &none).is_empty());
    assert_eq!(shown(&mut notices, &status(vec![mouse(1, None)])), [CONNECTED]);
}

#[test]
fn mice_that_were_there_at_login_are_quiet_unless_they_fail() {
    let mut notices = Notices::default();
    let login = status(vec![mouse(1, None), mouse(2, Some("why"))]);
    assert!(notices.show_new(&login, |_| bail!("no desktop yet")).is_err());
    assert_eq!(shown(&mut notices, &login), ["Mouse: Failed, see mousecurvectl status"]);
}

#[test]
fn switching_shows_what_was_switched() {
    let mut notices = Notices::default();
    assert!(shown(&mut notices, &switched(true, true)).is_empty());
    for (active, enabled, text) in [
        (false, true, "mousecurve: Acceleration off"),
        (true, true, "mousecurve: Acceleration on"),
        (true, false, "Mouse: Acceleration disabled"),
        (true, true, "Mouse: Acceleration enabled"),
        (true, false, "Mouse: Acceleration disabled"),
        (false, false, "mousecurve: Acceleration off"),
        (false, true, "Mouse: Acceleration off in mousecurve"),
    ] {
        assert_eq!(shown(&mut notices, &switched(active, enabled)), [text]);
        assert!(shown(&mut notices, &switched(active, enabled)).is_empty());
    }
}

#[test]
fn a_mouse_that_connects_without_acceleration_says_why() {
    for (active, enabled, text) in [
        (true, false, "Mouse: Mouse disabled in mousecurve"),
        (false, false, "Mouse: Mouse disabled in mousecurve"),
        (false, true, "Mouse: Acceleration off in mousecurve"),
    ] {
        let mut notices = Notices::default();
        let before = Applied { active, disabled: vec![] };
        shown(&mut notices, &Status::new(Ok(Config::default()), vec![], Ok(before), true));
        assert_eq!(shown(&mut notices, &switched(active, enabled)), [text]);
    }
}

#[test]
fn a_failure_shows_again_when_it_changes_or_the_mouse_reconnects() {
    let mut notices = running();
    let failed = |connection, why| status(vec![mouse(connection, Some(why))]);
    assert_eq!(shown(&mut notices, &failed(1, "why")), ["Mouse: Failed, see mousecurvectl status"]);
    assert!(shown(&mut notices, &failed(1, "why")).is_empty());
    assert_eq!(shown(&mut notices, &failed(1, "other")), ["Mouse: Failed, see mousecurvectl status"]);
    assert_eq!(shown(&mut notices, &failed(2, "other")), ["Mouse: Failed, see mousecurvectl status"]);
    assert_eq!(shown(&mut notices, &status(vec![mouse(2, None)])), [CONNECTED]);
}

#[test]
fn a_general_problem_is_one_notice_until_it_is_gone() {
    let config = || Ok(Config::default());
    let works = || vec![mouse(1, None)];
    let failed = || vec![mouse(1, Some("why")), mouse(2, Some("why"))];
    for problem in [
        Status::new(Err(anyhow!("bad file")), works(), applied(false), true),
        Status::new(config(), works(), Err(anyhow!("old engine")), true),
        Status::new(config(), failed(), Err(anyhow!("no maps")), false),
    ] {
        let mut notices = Notices::default();
        shown(&mut notices, &status(works()));
        assert_eq!(shown(&mut notices, &problem).len(), 1);
        assert!(shown(&mut notices, &problem).is_empty());
        assert_eq!(shown(&mut notices, &status(works())), ["mousecurve: Acceleration on"]);
        assert_eq!(shown(&mut notices, &problem).len(), 1);
    }
}

#[test]
fn a_problem_is_told_in_a_few_words() {
    let folder = tempfile::tempdir().unwrap();
    fs::create_dir(folder.path().join("profiles")).unwrap();
    fs::write(folder.path().join("profiles/Default.toml"), "[accel_x]\n").unwrap();
    let broken = Status::new(Config::load(folder.path()), vec![mouse(1, None)], applied(false), true);
    assert!(broken.problem.as_ref().unwrap().contains("unknown field `accel_x`"));
    assert_eq!(shown(&mut Notices::default(), &broken), ["mousecurve: Mistake in Default.toml"]);
}

#[test]
fn a_problem_hides_only_what_it_caused() {
    let mut notices = Notices::default();
    let mice = |failure| vec![mouse(1, None), mouse(2, failure)];
    let broken = |failure| Status::new(Err(anyhow!("bad file")), mice(failure), applied(false), true);
    assert_eq!(shown(&mut notices, &broken(None)).len(), 1);
    assert_eq!(shown(&mut notices, &broken(Some("why"))), ["Mouse: Failed, see mousecurvectl status"]);
    assert_eq!(shown(&mut notices, &status(mice(None))), ["mousecurve: Acceleration on"]);
}

#[test]
fn another_user_at_the_computer_is_no_problem() {
    let away = Status::new(Ok(Config::default()), vec![mouse(1, None)], Err(NotAtSeat.into()), true);
    assert!(shown(&mut running(), &away).is_empty());
}

#[test]
fn a_notice_that_could_not_be_shown_comes_back() {
    let mut notices = Notices::default();
    shown(&mut notices, &switched(true, true));
    for (status, text) in [
        (switched(false, true), "mousecurve: Acceleration off"),
        (switched(false, false), "Mouse: Acceleration disabled"),
    ] {
        assert!(notices.show_new(&status, |_| bail!("no desktop")).is_err());
        assert_eq!(shown(&mut notices, &status), [text]);
    }
}

#[test]
fn notices_survive_in_their_file_and_start_over_with_an_unknown_one() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("mousecurve/notices.json");
    let mut notices = Notices::load(&path).unwrap();
    shown(&mut notices, &status(vec![mouse(1, None), mouse(2, Some("why"))]));
    notices.save(&path).unwrap();
    assert_eq!(Notices::load(&path).unwrap(), notices);

    fs::write(&path, r#"{"problem":null,"mice":{"device":null}}"#).unwrap();
    assert_eq!(Notices::load(&path).unwrap(), Notices::default());
}
