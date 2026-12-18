use mousecurve_core::ipc::{Message, Request, Status};

#[test]
fn requests_round_trip_and_keep_the_old_step_aside_line() {
    for request in [Request::StepAside, Request::Speed] {
        assert_eq!(Request::from_line(&request.to_line()), Some(request));
    }
    assert_eq!(Request::StepAside.to_line(), "step_aside\n");
    assert_eq!(Request::from_line("nonsense\n"), None);
}

#[test]
fn a_status_without_the_newer_fields_reads_as_active() {
    let Message::Status(status) = Message::from_line(r#"{"status":{"problem":"","mice":[]}}"#).unwrap() else {
        panic!("not a status");
    };
    assert_eq!(status, Status::default());
    assert!(status.active);
}
