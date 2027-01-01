use anyhow::{Context, ensure};
use mousecurve_core::notices::{self, Notice, Notices};
use mousecurve_core::status::Status;
use std::process::{Command, Output};

const SERVER: &str = "org.freedesktop.Notifications";

fn run(command: &mut Command) -> anyhow::Result<String> {
    let name = command.get_program().to_string_lossy().into_owned();
    let Output { status, stdout, stderr } = command.output().with_context(|| format!("running {name}"))?;
    ensure!(status.success(), "{name}: {status}: {}", String::from_utf8_lossy(&stderr).trim_end());
    Ok(String::from_utf8(stdout)?.trim_end().to_owned())
}

/// The bus never gives this name to another program, also not to the same one after a restart.
fn desktop() -> Option<String> {
    let bus = "org.freedesktop.DBus";
    run(Command::new("busctl").args(["--user", "call", bus, "/", bus, "GetNameOwner", "s", SERVER])).ok()
}

fn close(number: u32) -> anyhow::Result<String> {
    let path = "/org/freedesktop/Notifications";
    let number = number.to_string();
    run(Command::new("busctl").args(["--user", "call", SERVER, path, SERVER, "CloseNotification", "u", &number]))
}

fn send(notice: &Notice, outdated: &[u32]) -> anyhow::Result<u32> {
    for &number in outdated {
        // Servers may refuse to close one that is gone already.
        let _ = close(number);
    }
    // Desktops read the body as markup, and notify-send itself reads backslashes in it as escapes.
    let body = notice.body.replace('\\', r"\\").replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let number = run(Command::new("notify-send")
        .args(["--print-id", "--app-name=mousecurve"])
        .arg(if notice.problem { "--icon=dialog-warning" } else { "--icon=input-mouse" })
        .args(["--hint=string:desktop-entry:net.greinerpetter.mousecurve", "--", &notice.title, &body]))?;
    number.parse().with_context(|| format!("notify-send printed {number:?}"))
}

pub fn show_new(problem: Option<&anyhow::Error>) -> anyhow::Result<()> {
    let path = notices::path()?;
    let mut notices = Notices::load(&path)?;
    notices.use_desktop(desktop());
    loop {
        let before = notices.clone();
        let mut status = Status::read();
        if problem.is_some() {
            status.summary.get_or_insert_with(|| "Settings could not be applied".to_owned());
        }
        let shown = notices.show_new(&status, send);
        if notices == before {
            return shown;
        }
        notices.save(&path)?;
        shown?;
        // systemd does not start the service again for a mouse that connects while it runs.
    }
}
