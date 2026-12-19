use mousecurve_core::engine;
use std::collections::HashMap;
use std::io::{self, Write};
use std::thread::sleep;
use std::time::Duration;

const INTERVAL: Duration = Duration::from_millis(8);

pub fn run() -> anyhow::Result<()> {
    let mut stdout = io::stdout();
    let mut reports = HashMap::new();
    loop {
        for mouse in engine::attached() {
            let Ok(stats) = engine::stats(&mouse.device) else { continue };
            if reports.insert(mouse.device, stats.reports).is_some_and(|last| last != stats.reports) {
                writeln!(stdout, "{:.2}", stats.speed())?;
            }
        }
        sleep(INTERVAL);
    }
}
