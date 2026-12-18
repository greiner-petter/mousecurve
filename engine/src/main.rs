mod clients;
mod devices;
mod discovery;
mod engine;
mod handover;
mod mouse;
mod server;
mod settings;
mod twin;

use anyhow::Context;
use engine::Engine;

fn main() -> anyhow::Result<()> {
    let mut logger = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"));
    // systemd sets JOURNAL_STREAM for services, and journald stamps each line itself.
    if std::env::var_os("JOURNAL_STREAM").is_some() {
        logger.format_timestamp(None);
    }
    logger.init();
    Engine::start()?.run().context("the input loop stopped")
}
