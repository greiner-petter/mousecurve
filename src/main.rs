//! mousecurve: userspace mouse acceleration with Raw Accel's curves.
//!
//! mousecurve            open the settings window
//! mousecurve daemon     run the acceleration (normally as a systemd user service)
//! mousecurve curve      print the current curve as a table

mod accel;
mod config;
mod daemon;
mod gui;

fn print_curve() -> anyhow::Result<()> {
    let cfg = config::load()?;
    cfg.profile.validate().map_err(anyhow::Error::msg)?;
    let m = accel::Modifier::new(&cfg.profile);
    println!("# {} ({}), config {}", cfg.profile.accel.mode.label(), if cfg.profile.accel.gain { "gain" } else { "legacy" }, config::path().display());
    println!("# speed(counts/ms)  sensitivity  output(counts/ms)");
    for x in [0.1, 0.25, 0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 15.0, 20.0, 30.0, 50.0, 100.0, 200.0, 500.0] {
        let s = m.curve_at(x) * cfg.profile.sensitivity;
        println!("{x:10.2} {s:14.4} {:14.2}", s * x);
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    match std::env::args().nth(1).as_deref() {
        None | Some("gui") => gui::run(),
        Some("daemon") => daemon::run(),
        Some("curve") => print_curve(),
        Some(other) => {
            eprintln!("unknown command {other}\nusage: mousecurve [gui | daemon | curve]");
            std::process::exit(2);
        }
    }
}
