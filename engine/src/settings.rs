use crate::engine::Engine;
use log::{info, warn};
use mousecurve_core::config::Config;
use nix::sys::inotify::{AddWatchFlags, InitFlags, Inotify};
use std::io;
use std::path::Path;

/// The directory rather than the file, to see the atomic renames that replace it.
pub fn watch_directory(directory: &Path) -> io::Result<Inotify> {
    let watcher = Inotify::init(InitFlags::IN_NONBLOCK | InitFlags::IN_CLOEXEC)?;
    let events = AddWatchFlags::IN_CLOSE_WRITE
        | AddWatchFlags::IN_MOVED_TO
        | AddWatchFlags::IN_MOVED_FROM
        | AddWatchFlags::IN_DELETE
        | AddWatchFlags::IN_CREATE;
    watcher.add_watch(directory, events)?;
    Ok(watcher)
}

impl Engine {
    pub fn settings_changed(&self) -> bool {
        let name = self.path.file_name();
        let mut changed = false;
        while let Ok(events) = self.watcher.read_events()
            && !events.is_empty()
        {
            changed |= events.iter().any(|event| event.name.as_deref() == name);
        }
        changed
    }

    pub fn reload(&mut self) {
        self.problem = match Config::load(&self.path) {
            Ok(config) => {
                if config != self.config {
                    info!("applying the changed settings");
                    self.config = config;
                    for key in self.mice.iter().map(|(key, _)| key).collect::<Vec<_>>() {
                        self.configure(key);
                    }
                }
                String::new()
            }
            Err(error) => {
                let problem = format!("{error:#}");
                warn!("keeping the previous settings: {problem}");
                problem
            }
        };
        self.publish();
    }
}
