use super::{Window, problem_card};
use adw::prelude::*;
use gtk::{gio, glib};
use mousecurve_core::accel::Profile;
use mousecurve_core::config::Profiles;
use std::rc::Rc;

const SWITCH: &str = "profile";
const SHOW_BROKEN: &str = "broken-profile";
const RESET: &str = "reset-profile";
const DELETE: &str = "delete-profile";

fn sentence(error: &anyhow::Error) -> String {
    let text = error.to_string();
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

fn menu(profiles: &Profiles) -> gio::Menu {
    let entry = |name: &str, label: &str, action: &str| {
        let item = gio::MenuItem::new(Some(&label.replace('_', "__")), None);
        item.set_action_and_target_value(Some(&format!("win.{action}")), Some(&name.to_variant()));
        item
    };
    let choices = gio::Menu::new();
    for (name, _) in profiles.iter() {
        choices.append_item(&entry(name, name, SWITCH));
    }
    for (name, _) in profiles.broken() {
        choices.append_item(&entry(name, &format!("{name} (has a mistake)"), SHOW_BROKEN));
    }
    let edit = gio::Menu::new();
    edit.append(Some("_New…"), Some("win.new-profile"));
    edit.append(Some("D_uplicate…"), Some("win.duplicate-profile"));
    edit.append(Some("_Rename…"), Some("win.rename-profile"));
    edit.append(Some("Reset to _Defaults"), Some(&format!("win.{RESET}")));
    edit.append(Some("De_lete"), Some(&format!("win.{DELETE}")));
    let menu = gio::Menu::new();
    menu.append_section(None, &choices);
    menu.append_section(None, &edit);
    menu
}

impl Window {
    pub(super) fn add_profile_actions(self: &Rc<Self>) {
        let text = Some(glib::VariantTy::STRING);
        let switch = gio::SimpleAction::new_stateful(SWITCH, text, &"".to_variant());
        switch.connect_activate(weak!(self, |window, _, name| {
            if let Some(name) = name.and_then(glib::Variant::str) {
                window.change_profiles(|profiles| profiles.select(name));
            }
        }));
        self.window.add_action(&switch);
        let broken = gio::SimpleAction::new(SHOW_BROKEN, text);
        broken.connect_activate(weak!(self, |window, _, name| {
            if let Some(name) = name.and_then(glib::Variant::str) {
                window.show_broken_profile(name);
            }
        }));
        self.window.add_action(&broken);

        self.add_action("new-profile", |window| {
            glib::spawn_future_local(async move { window.new_profile().await });
        });
        self.add_action("duplicate-profile", |window| {
            glib::spawn_future_local(async move { window.duplicate_profile().await });
        });
        self.add_action("rename-profile", |window| {
            glib::spawn_future_local(async move { window.rename_profile().await });
        });
        self.add_action(RESET, |window| window.reset_profile());
        self.add_action(DELETE, |window| window.delete_profile());
    }

    pub(super) fn show_profiles(&self) {
        let config = self.config.borrow();
        self.profile_button.set_label(config.profiles.name());
        self.profile_button.set_menu_model(Some(&menu(&config.profiles)));
        if let Some(action) = self.window.lookup_action(SWITCH).and_downcast::<gio::SimpleAction>() {
            action.set_state(&config.profiles.name().to_variant());
        }
        drop(config);
        self.update_profile_actions();
    }

    pub(super) fn update_profile_actions(&self) {
        let config = self.config.borrow();
        for (name, enabled) in
            [(RESET, *config.profiles.current() != Profile::default()), (DELETE, config.profiles.iter().len() > 1)]
        {
            if let Some(action) = self.window.lookup_action(name).and_downcast::<gio::SimpleAction>() {
                action.set_enabled(enabled);
            }
        }
    }

    fn change_profiles(self: &Rc<Self>, change: impl FnOnce(&mut Profiles) -> anyhow::Result<()>) {
        if self.file_problem.borrow().is_some() {
            return;
        }
        self.save_now();
        let mut profiles = self.savable().profiles;
        match change(&mut profiles) {
            Ok(()) => self.replace_profiles(profiles),
            Err(error) => self.toast(&sentence(&error)),
        }
    }

    async fn ask_name(&self, heading: &str, accept: &str, suggestion: &str) -> Option<String> {
        let name = adw::EntryRow::builder().title("Name").text(suggestion).activates_default(true).build();
        let group = adw::PreferencesGroup::new();
        group.add(&name);
        let dialog = adw::AlertDialog::builder()
            .heading(heading)
            .extra_child(&group)
            .close_response("cancel")
            .default_response("accept")
            .focus_widget(&name)
            .build();
        dialog.add_responses(&[("cancel", "_Cancel"), ("accept", accept)]);
        dialog.set_response_appearance("accept", adw::ResponseAppearance::Suggested);

        let profiles = self.config.borrow().profiles.clone();
        let check = {
            let dialog = dialog.downgrade();
            move |entry: &adw::EntryRow| {
                let Some(dialog) = dialog.upgrade() else { return };
                let text = entry.text();
                let wanted = text.trim();
                let problem = if wanted.is_empty() || wanted == profiles.name() {
                    None
                } else {
                    profiles.ensure_free(wanted).err().map(|error| sentence(&error))
                };
                let usable = problem.is_none() && !wanted.is_empty() && wanted != profiles.name();
                dialog.set_response_enabled("accept", usable);
                dialog.set_body(&problem.unwrap_or_default());
            }
        };
        check(&name);
        name.connect_changed(check);
        let answer = dialog.choose_future(Some(&self.window)).await;
        (answer == "accept").then(|| name.text().trim().to_owned())
    }

    async fn new_profile(self: Rc<Self>) {
        if let Some(name) = self.ask_name("New Profile", "_Create", "").await {
            self.change_profiles(|profiles| {
                let name = profiles.add(&name, Profile::default());
                profiles.select(&name)
            });
        }
    }

    async fn duplicate_profile(self: Rc<Self>) {
        let (current, profile) = self.current_profile();
        let suggestion = self.config.borrow().profiles.clone().add(&current, profile);
        if let Some(name) = self.ask_name("Duplicate Profile", "_Duplicate", &suggestion).await {
            self.change_profiles(|profiles| {
                let name = profiles.add(&name, profiles.current().clone());
                profiles.select(&name)
            });
        }
    }

    async fn rename_profile(self: Rc<Self>) {
        let current = self.config.borrow().profiles.name().to_owned();
        if let Some(name) = self.ask_name("Rename Profile", "_Rename", &current).await {
            self.change_profiles(|profiles| profiles.rename(&current, &name));
        }
    }

    fn reset_profile(self: Rc<Self>) {
        let (name, before) = self.current_profile();
        self.change_profiles(|profiles| {
            *profiles.current_mut() = Profile::default();
            Ok(())
        });
        self.toast_with_undo("Reset to the defaults", move |window| {
            window.change_profiles(|profiles| {
                profiles.select(&name)?;
                *profiles.current_mut() = before.clone();
                Ok(())
            });
        });
    }

    fn delete_profile(self: Rc<Self>) {
        let (name, before) = self.current_profile();
        self.change_profiles(|profiles| {
            let names: Vec<String> = profiles.iter().map(|(name, _)| name.to_owned()).collect();
            let index = names.iter().position(|other| *other == name).unwrap_or_default();
            let neighbor = names.get(index + 1).or_else(|| names.get(index.checked_sub(1)?));
            profiles.select(neighbor.unwrap_or(&name))?;
            profiles.remove(&name)
        });
        self.toast_with_undo(&format!("Deleted “{name}”"), move |window| {
            window.change_profiles(|profiles| {
                let name = profiles.add(&name, before.clone());
                profiles.select(&name)
            });
        });
    }

    fn current_profile(&self) -> (String, Profile) {
        let profiles = self.savable().profiles;
        (profiles.name().to_owned(), profiles.current().clone())
    }

    fn show_broken_profile(self: &Rc<Self>, name: &str) {
        let profiles = self.config.borrow().profiles.clone();
        let Some((_, problem)) = profiles.broken().find(|(broken, _)| *broken == name) else { return };
        let dialog = adw::AlertDialog::builder()
            .heading(format!("“{name}” Has a Mistake"))
            .body("Fix it in the profile's file to use it.")
            .extra_child(&problem_card(problem))
            .close_response("close")
            .build();
        dialog.add_responses(&[("close", "_Close"), ("open", "_Open File")]);
        let file = self.folder.join("profiles").join(format!("{name}.toml"));
        dialog.connect_response(
            Some("open"),
            weak!(self, |window, _, _| {
                window.open_file(&file);
            }),
        );
        dialog.present(Some(&self.window));
    }
}
