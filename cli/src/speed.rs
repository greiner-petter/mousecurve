use anyhow::Context;
use mousecurve_core::engine;
use std::thread::sleep;
use std::time::Duration;

const INTERVAL: Duration = Duration::from_millis(8);

pub fn print() -> anyhow::Result<()> {
    let mut last = None;
    loop {
        let stats = engine::stats().context("can not read the speed; `mousecurvectl status` may tell why")?;
        if last.replace(stats.reports).is_some_and(|last| last != stats.reports) {
            println!("{:.2}", stats.speed());
        }
        sleep(INTERVAL);
    }
}
