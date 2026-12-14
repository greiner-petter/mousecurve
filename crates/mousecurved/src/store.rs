use log::warn;
use mousecurve_profile::Settings;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    User(u32),
    LoginScreen,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stored {
    pub version: u64,
    pub settings: Settings,
}

pub enum SaveError {
    Conflict { current: u64 },
    Io(io::Error),
}

pub struct SettingsStore {
    root: PathBuf,
}

impl SettingsStore {
    pub fn open(root: &Path) -> io::Result<Self> {
        fs::create_dir_all(root.join("users"))?;
        Ok(Self { root: root.to_path_buf() })
    }

    fn path(&self, owner: Owner) -> PathBuf {
        match owner {
            Owner::User(uid) => self.root.join("users").join(format!("{uid}.toml")),
            Owner::LoginScreen => self.root.join("login-screen.toml"),
        }
    }

    fn read(&self, owner: Owner) -> Option<Stored> {
        let path = self.path(owner);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
            Err(error) => {
                warn!("could not read {}: {error}", path.display());
                return None;
            }
        };
        match toml::from_str::<Stored>(&text) {
            Ok(stored) if stored.settings.validate().is_ok() => Some(stored),
            _ => {
                warn!("{} is damaged, moving it aside", path.display());
                let _ = fs::rename(&path, path.with_extension("toml.damaged"));
                None
            }
        }
    }

    pub fn load(&self, owner: Owner) -> Stored {
        self.read(owner).unwrap_or_else(|| match owner {
            Owner::User(_) => Stored { version: 0, settings: self.load(Owner::LoginScreen).settings },
            Owner::LoginScreen => Stored { version: 0, settings: Settings::default() },
        })
    }

    pub fn save(&self, owner: Owner, expected_version: u64, settings: Settings) -> Result<u64, SaveError> {
        let current = self.read(owner).map_or(0, |stored| stored.version);
        if current != expected_version {
            return Err(SaveError::Conflict { current });
        }
        let stored = Stored { version: current + 1, settings };
        let text = toml::to_string_pretty(&stored).map_err(|e| SaveError::Io(io::Error::other(e)))?;
        let path = self.path(owner);
        let temporary = path.with_extension("toml.new");
        let mut file = fs::File::create(&temporary).map_err(SaveError::Io)?;
        file.write_all(text.as_bytes()).and_then(|()| file.sync_all()).map_err(SaveError::Io)?;
        fs::rename(&temporary, &path).map_err(SaveError::Io)?;
        Ok(stored.version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temporary_store() -> (SettingsStore, PathBuf) {
        let root = std::env::temp_dir().join(format!(
            "mousecurve-store-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&root);
        (SettingsStore::open(&root).expect("store opens"), root)
    }

    #[test]
    fn users_start_from_the_login_screen_settings() {
        let (store, root) = temporary_store();
        let mut settings = Settings::default();
        settings.profiles[0].output_dpi = 1600.0;
        assert_eq!(store.save(Owner::LoginScreen, 0, settings.clone()).ok(), Some(1));
        let loaded = store.load(Owner::User(1000));
        assert_eq!(loaded.version, 0);
        assert_eq!(loaded.settings, settings);
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn stale_versions_are_rejected() {
        let (store, root) = temporary_store();
        assert_eq!(store.save(Owner::User(1000), 0, Settings::default()).ok(), Some(1));
        assert!(matches!(
            store.save(Owner::User(1000), 0, Settings::default()),
            Err(SaveError::Conflict { current: 1 })
        ));
        assert_eq!(store.save(Owner::User(1000), 1, Settings::default()).ok(), Some(2));
        assert_eq!(store.load(Owner::User(1000)).version, 2);
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn damaged_files_are_moved_aside() {
        let (store, root) = temporary_store();
        fs::write(root.join("users").join("1000.toml"), "not = [valid").expect("write");
        assert_eq!(store.load(Owner::User(1000)).version, 0);
        assert!(root.join("users").join("1000.toml.damaged").exists());
        fs::remove_dir_all(root).ok();
    }
}
