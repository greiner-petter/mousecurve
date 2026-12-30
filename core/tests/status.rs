use anyhow::anyhow;
use mousecurve_core::accel::Profile;
use mousecurve_core::config::{Config, MouseIdentity};
use mousecurve_core::engine::{Applied, Mouse, MouseId, NotAtSeat};
use mousecurve_core::status::{MouseState, State, Status};

fn mouse(product: u16, problem: Option<&str>) -> Mouse {
    let identity = MouseIdentity { name: "Mouse".to_owned(), vendor: 0x046d, product };
    Mouse { device: format!("0003:046D:{product:04X}.0001"), identity, problem: problem.map(str::to_owned) }
}

fn applied(active: bool, disabled: &[&Mouse]) -> anyhow::Result<Applied> {
    Ok(Applied { active, disabled: disabled.iter().map(|mouse| MouseId::from(&mouse.identity)).collect() })
}

fn states(status: &Status) -> Vec<MouseState> {
    status.mice.iter().map(|entry| entry.state).collect()
}

#[test]
fn a_failed_mouse_does_not_hide_that_another_works() {
    let mice = vec![mouse(1, None), mouse(2, Some("why"))];
    let status = Status::new(Ok(Config::default()), mice, applied(true, &[]), true);
    assert_eq!((status.state, &status.problem), (State::On, &None));
    assert_eq!(states(&status), [MouseState::Accelerated, MouseState::Failed]);
}

#[test]
fn mice_show_what_the_engine_does_and_not_what_the_settings_say() {
    let mice = vec![mouse(1, None), mouse(2, None)];
    let mut config = Config { active: false, ..Config::default() };
    config.mouse_mut(&mice[0].identity).enabled = false;
    let status = Status::new(Ok(config.clone()), mice.clone(), applied(true, &[&mice[1]]), true);
    assert_eq!((status.state, status.active), (State::On, Some(true)));
    assert_eq!(states(&status), [MouseState::Accelerated, MouseState::SwitchedOff]);
    let status = Status::new(Ok(config), mice.clone(), applied(false, &[&mice[1]]), true);
    assert_eq!((status.state, status.active), (State::Off, Some(false)));
    assert_eq!(states(&status), [MouseState::PassedThrough, MouseState::SwitchedOff]);
}

#[test]
fn without_an_answer_the_settings_tell() {
    let mice = vec![mouse(1, None), mouse(2, None)];
    let mut config = Config::default();
    config.mouse_mut(&mice[1].identity).enabled = false;
    let status = Status::new(Ok(config), mice, Err(NotAtSeat.into()), true);
    assert_eq!(status.active, None);
    assert_eq!(states(&status), [MouseState::Accelerated, MouseState::SwitchedOff]);
}

#[test]
fn the_profile_in_use_is_known_only_with_a_readable_file() {
    let mut config = Config::default();
    let name = config.profiles.add("Gaming", Profile::default());
    config.profiles.select(&name).unwrap();
    let status = |config| Status::new(config, vec![], applied(true, &[]), true);
    assert_eq!(status(Ok(config)).profile.as_deref(), Some("Gaming"));
    assert_eq!(status(Err(anyhow!("bad file"))).profile, None);
}

#[test]
fn whatever_stops_every_mouse_has_a_state_and_a_problem() {
    let config = || Ok(Config::default());
    let works = || vec![mouse(1, None)];
    let failed = || vec![mouse(1, Some("why"))];
    for (status, state) in [
        (Status::new(Err(anyhow!("bad file")), works(), applied(true, &[]), true), State::Problem),
        (Status::new(config(), failed(), Err(anyhow!("no maps")), false), State::Unsupported),
        (Status::new(config(), vec![], Err(anyhow!("no maps")), true), State::NoMice),
        (Status::new(config(), failed(), Err(anyhow!("no maps")), true), State::Failed),
        (Status::new(config(), works(), Err(NotAtSeat.into()), true), State::NoAccess),
        (Status::new(config(), works(), Err(anyhow!("old engine")), true), State::Problem),
    ] {
        assert_eq!(status.state, state);
        assert!(status.problem.is_some());
    }
}
