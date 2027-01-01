use anyhow::{anyhow, bail};
use mousecurve_core::accel::{AccelArgs, Mode, Profile};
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

/// Profiles with a curve, the first one in use.
fn config(profiles: &[&str]) -> Config {
    let accel_x = AccelArgs { mode: Mode::Natural, ..AccelArgs::default() };
    let curve = Profile { accel_x, ..Profile::default() };
    let mut config = Config::default();
    config.profiles.rename("Default", profiles[0]).unwrap();
    *config.profiles.current_mut() = curve.clone();
    for name in &profiles[1..] {
        config.profiles.add(name, curve.clone());
    }
    config
}

fn status(mice: Vec<Mouse>) -> Status {
    Status::new(Ok(config(&["Default"])), mice, applied(true), true)
}

fn with(config: &Config, active: bool, mice: Vec<Mouse>) -> Status {
    Status::new(Ok(config.clone()), mice, applied(active), true)
}

fn switched(active: bool, enabled: bool) -> Status {
    let mouse = mouse(1, None);
    let disabled = if enabled { vec![] } else { vec![MouseId::from(&mouse.identity)] };
    Status::new(Ok(config(&["Default"])), vec![mouse], Ok(Applied { active, disabled }), true)
}

fn shown(notices: &mut Notices, status: &Status) -> Vec<String> {
    let mut texts = Vec::new();
    notices
        .show_new(status, |notice, _| {
            texts.push(format!("{}: {}", notice.title, notice.body));
            Ok(0)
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
    assert!(notices.show_new(&login, |_, _| bail!("no desktop yet")).is_err());
    assert_eq!(shown(&mut notices, &login), ["Mouse: Failed, details in mousecurve"]);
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
    assert_eq!(shown(&mut notices, &failed(1, "why")), ["Mouse: Failed, details in mousecurve"]);
    assert!(shown(&mut notices, &failed(1, "why")).is_empty());
    assert_eq!(shown(&mut notices, &failed(1, "other")), ["Mouse: Failed, details in mousecurve"]);
    assert_eq!(shown(&mut notices, &failed(2, "other")), ["Mouse: Failed, details in mousecurve"]);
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
    assert_eq!(shown(&mut Notices::default(), &broken), ["Mistake in Default.toml: Acceleration is off"]);
}

#[test]
fn a_problem_hides_only_what_it_caused() {
    let mut notices = Notices::default();
    let mice = |failure| vec![mouse(1, None), mouse(2, failure)];
    let broken = |failure| Status::new(Err(anyhow!("bad file")), mice(failure), applied(false), true);
    assert_eq!(shown(&mut notices, &broken(None)).len(), 1);
    assert_eq!(shown(&mut notices, &broken(Some("why"))), ["Mouse: Failed, details in mousecurve"]);
    assert_eq!(shown(&mut notices, &status(mice(None))), ["mousecurve: Acceleration on"]);
}

#[test]
fn a_problem_says_what_the_engine_does_meanwhile() {
    let broken = || Err(anyhow!("bad file"));
    for (status, text) in [
        (Status::new(broken(), vec![], applied(true), true), "Settings can not be read: Your last curve stays on"),
        (Status::new(broken(), vec![], applied(false), true), "Settings can not be read: Acceleration is off"),
        (
            Status::new(Ok(config(&["A"])), vec![mouse(1, None)], Err(anyhow!("old")), true),
            "The engine does not answer: Details in mousecurve",
        ),
        (
            Status::new(Ok(config(&["A"])), vec![], applied(false), false),
            "This kernel lacks HID-BPF: Acceleration can not work",
        ),
    ] {
        assert_eq!(shown(&mut running(), &status), [text]);
    }
}

#[test]
fn a_mouse_that_connects_during_a_problem_says_what_it_gets() {
    for (active, text) in [(true, CONNECTED), (false, "Mouse: Settings can not be read")] {
        let broken = |mice| Status::new(Err(anyhow!("bad file")), mice, applied(active), true);
        let mut notices = running();
        assert_eq!(shown(&mut notices, &broken(vec![])).len(), 1);
        assert_eq!(shown(&mut notices, &broken(vec![mouse(1, None)])), [text]);
        assert!(shown(&mut notices, &broken(vec![mouse(1, None)])).is_empty());
    }
}

#[test]
fn switching_the_profile_names_it() {
    let mut notices = running();
    let status = |profiles: &[&str], active| with(&config(profiles), active, vec![]);
    assert!(shown(&mut notices, &status(&["Default", "B"], true)).is_empty());
    for (profiles, active, text) in [
        (["B", "Default"], true, "mousecurve: Profile B, acceleration on"),
        (["Default", "B"], false, "mousecurve: Profile Default, acceleration off"),
        (["B", "Default"], false, "mousecurve: Profile B, acceleration off"),
    ] {
        assert_eq!(shown(&mut notices, &status(&profiles, active)), [text]);
        assert!(shown(&mut notices, &status(&profiles, active)).is_empty());
    }
    assert!(shown(&mut notices, &status(&["Renamed", "Default"], false)).is_empty());
}

#[test]
fn a_mouse_names_the_profile_if_there_are_several() {
    let connected = with(&config(&["B", "Default"]), true, vec![mouse(1, None)]);
    let mut notices = Notices::default();
    shown(&mut notices, &with(&config(&["B", "Default"]), true, vec![]));
    assert_eq!(shown(&mut notices, &connected), ["Mouse: Acceleration enabled (B)"]);
}

#[test]
fn a_profile_without_a_curve_does_not_claim_to_accelerate() {
    let mut flat = Config::default();
    let mut notices = running();
    assert_eq!(shown(&mut notices, &with(&flat, true, vec![mouse(1, None)])), ["Mouse: Curve off in mousecurve"]);
    assert_eq!(shown(&mut notices, &with(&flat, false, vec![])), ["mousecurve: Acceleration off"]);
    assert_eq!(shown(&mut notices, &with(&flat, true, vec![])), ["mousecurve: Acceleration on, curve off"]);
    flat.profiles.add("B", Profile::default());
    flat.profiles.select("B").unwrap();
    assert_eq!(shown(&mut notices, &with(&flat, true, vec![])), ["mousecurve: Profile B, curve off"]);
}

#[test]
fn one_mouse_with_several_devices_is_one_notice() {
    let mut notices = running();
    assert_eq!(shown(&mut notices, &status(vec![mouse(1, None), mouse(2, None)])), [CONNECTED]);
    assert!(shown(&mut notices, &status(vec![mouse(1, None), mouse(2, None), mouse(3, None)])).is_empty());
    assert_eq!(shown(&mut notices, &status(vec![mouse(4, None), mouse(5, None)])), [CONNECTED]);
}

#[test]
fn a_new_notice_closes_those_it_makes_outdated() {
    let other = |problem: Option<&str>| {
        let identity = MouseIdentity { name: "Other".to_owned(), vendor: 1, product: 2 };
        Mouse { device: "0003:0001:0002.0009".to_owned(), identity, problem: problem.map(str::to_owned) }
    };
    let mut number = 0;
    let mut closed = |notices: &mut Notices, status: &Status| {
        let mut closed = Vec::new();
        let show = |_: &_, outdated: &[u32]| {
            closed.extend_from_slice(outdated);
            number += 1;
            Ok(number)
        };
        notices.show_new(status, show).unwrap();
        closed
    };
    let mut notices = running();
    notices.use_desktop(Some("first".to_owned()));
    let mice = |connection| vec![mouse(connection, None), other(Some("why"))];
    assert!(closed(&mut notices, &status(mice(1))).is_empty());
    assert_eq!(closed(&mut notices, &status(mice(2))), [1]);
    assert_eq!(closed(&mut notices, &with(&config(&["Default"]), false, mice(2))), [3]);
    assert_eq!(closed(&mut notices, &status(mice(2))), [4]);
    assert_eq!(closed(&mut notices, &status(vec![mouse(2, None), other(None)])), [2]);

    notices.use_desktop(Some("restarted".to_owned()));
    assert!(closed(&mut notices, &status(mice(3))).is_empty());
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
        assert!(notices.show_new(&status, |_, _| bail!("no desktop")).is_err());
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
