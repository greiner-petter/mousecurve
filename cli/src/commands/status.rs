use mousecurve_core::status::Status;

pub fn lines(status: &Status) -> Vec<String> {
    let mut lines = Vec::from_iter(status.problem.clone());
    for entry in &status.mice {
        let identity = &entry.mouse.identity;
        let state = entry.state.to_string();
        let mut line = format!("{}  {state:<16} {}", identity.id(), identity.name);
        if let Some(problem) = &entry.mouse.problem {
            line += &format!(": {problem}");
        }
        lines.push(line);
    }
    lines
}

pub fn run(json: bool) -> anyhow::Result<()> {
    let status = Status::read();
    if json {
        println!("{}", serde_json::to_string(&status)?);
        return Ok(());
    }
    println!("acceleration: {}", status.state);
    for line in lines(&status) {
        println!("{line}");
    }
    Ok(())
}
