use anyhow::{Context, ensure};
use mousecurve_core::notices::{self, Notice, Notices};
use mousecurve_core::status::Status;
use std::process::Command;

fn send(notice: &Notice) -> anyhow::Result<()> {
    // Desktops read the body as markup, and notify-send itself reads backslashes in it as escapes.
    let body = notice.body.replace('\\', r"\\").replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let status = Command::new("notify-send")
        .args(["--app-name=mousecurve", "--icon=input-mouse"])
        .args(["--hint=string:desktop-entry:net.greinerpetter.mousecurve", "--", &notice.title, &body])
        .status()
        .context("running notify-send")?;
    ensure!(status.success(), "notify-send: {status}");
    Ok(())
}

pub fn show_new() -> anyhow::Result<()> {
    let path = notices::path()?;
    let before = Notices::load(&path)?;
    let mut notices = before.clone();
    let shown = notices.show_new(&Status::read(), send);
    if notices != before {
        notices.save(&path)?;
    }
    shown
}
