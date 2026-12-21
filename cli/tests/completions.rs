use std::process::Command;

/// Packages install these files, so they have to match the commands.
#[test]
fn completion_files_are_current() {
    for (shell, file) in [("bash", "mousecurvectl.bash"), ("zsh", "_mousecurvectl"), ("fish", "mousecurvectl.fish")] {
        let output = Command::new(env!("CARGO_BIN_EXE_mousecurvectl")).args(["completions", shell]).output().unwrap();
        let path = format!("{}/../install/completions/{file}", env!("CARGO_MANIFEST_DIR"));
        let committed = std::fs::read(&path).unwrap();
        assert!(
            output.stdout == committed,
            "{file} is out of date; run: cargo run -p mousecurve-cli -- completions {shell} > install/completions/{file}"
        );
    }
}
