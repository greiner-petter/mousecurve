use mousecurve_core::engine;
use std::io::{self, Write};
use std::thread::sleep;
use std::time::Duration;

const INTERVAL: Duration = Duration::from_millis(8);

pub fn run() -> anyhow::Result<()> {
    let mut stdout = io::stdout();
    let mut last = None;
    loop {
        if let Ok(stats) = engine::stats()
            && last.replace(stats.reports).is_some_and(|last| last != stats.reports)
        {
            writeln!(stdout, "{:.2}", stats.speed())?;
        }
        sleep(INTERVAL);
    }
}
