use anyhow::anyhow;
use mousecurve_core::accel::Profile;
use mousecurve_core::config::{Config, MouseIdentity};
use mousecurve_core::engine::{Mouse, NotAtSeat};
use mousecurve_core::status::{MouseState, State, Status};

fn mouse(product: u16, problem: Option<&str>) -> Mouse {
    let identity = MouseIdentity { name: "Mouse".to_owned(), vendor: 0x046d, product };
    Mouse { device: format!("0003:046D:{product:04X}.0001"), identity, problem: problem.map(str::to_owned) }
}

fn states(status: &Status) -> Vec<MouseState> {
    status.mice.iter().map(|entry| entry.state).collect()
}

#[test]
fn a_failed_mouse_does_not_hide_that_another_works() {
    let status = Status::new(Ok(Config::default()), vec![mouse(1, None), mouse(2, Some("why"))], Ok(()), true);
    assert_eq!((status.state, &status.problem), (State::On, &None));
    assert_eq!(states(&status), [MouseState::Accelerated, MouseState::Failed]);
}

#[test]
fn mice_follow_the_settings() {
    let mice = vec![mouse(1, None), mouse(2, None)];
    let mut config = Config::default();
    config.mouse_mut(&mice[1].identity).enabled = false;
    let status = Status::new(Ok(config.clone()), mice.clone(), Ok(()), true);
    assert_eq!(states(&status), [MouseState::Accelerated, MouseState::SwitchedOff]);
    config.active = false;
    let status = Status::new(Ok(config), mice, Ok(()), true);
    assert_eq!(status.state, State::Off);
    assert_eq!(states(&status), [MouseState::PassedThrough, MouseState::SwitchedOff]);
}

#[test]
fn the_profile_in_use_is_known_only_with_a_readable_file() {
    let mut config = Config::default();
    let name = config.profiles.add("Gaming", Profile::default());
    config.profiles.select(&name).unwrap();
    assert_eq!(Status::new(Ok(config), vec![], Ok(()), true).profile.as_deref(), Some("Gaming"));
    assert_eq!(Status::new(Err(anyhow!("bad file")), vec![], Ok(()), true).profile, None);
}

#[test]
fn whatever_stops_every_mouse_has_a_state_and_a_problem() {
    let config = || Ok(Config::default());
    let works = || vec![mouse(1, None)];
    let failed = || vec![mouse(1, Some("why"))];
    for (status, state) in [
        (Status::new(Err(anyhow!("bad file")), works(), Ok(()), true), State::Problem),
        (Status::new(config(), failed(), Err(anyhow!("no maps")), false), State::Unsupported),
        (Status::new(config(), vec![], Err(anyhow!("no maps")), true), State::NoMice),
        (Status::new(config(), failed(), Err(anyhow!("no maps")), true), State::Problem),
        (Status::new(config(), works(), Err(NotAtSeat.into()), true), State::NoAccess),
        (Status::new(config(), works(), Err(anyhow!("old engine")), true), State::Problem),
    ] {
        assert_eq!(status.state, state);
        assert!(status.problem.is_some());
    }
}
