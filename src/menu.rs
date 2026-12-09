//! Native macOS menu bar.
//!
//! Menu key equivalents are handled by AppKit before the key reaches the
//! window, so every item with a shortcut must be routed back into the app
//! here: file/view commands become [`Action`]s, and edit commands (copy,
//! paste, undo, ...) are turned into the egui input events the focused text
//! field expects.

use eframe::egui::{self, ThemePreference};
use muda::accelerator::{Accelerator, Code, Modifiers as M};
use muda::{AboutMetadata, CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use crate::Action;
use std::sync::mpsc;


const ACTIONS: &[(&str, Action)] = &[
    ("open", Action::Open),
    ("save", Action::Save),
    ("save_as", Action::SaveAs),
    ("close", Action::Close),
    ("larger", Action::Larger),
    ("smaller", Action::Smaller),
    ("actual_size", Action::ActualSize),
    ("serif", Action::Serif),
    ("sans", Action::Sans),
    ("theme_light", Action::ThemeLight),
    ("theme_dark", Action::ThemeDark),
    ("theme_auto", Action::ThemeAuto),
    ("undo", Action::Undo),
    ("redo", Action::Redo),
    ("cut", Action::Cut),
    ("copy", Action::Copy),
    ("paste", Action::Paste),
    ("select_all", Action::SelectAll),
];

pub struct MenuBar {
    _menu: Menu,
    save: MenuItem,
    save_as: MenuItem,
    serif: CheckMenuItem,
    sans: CheckMenuItem,
    /// Light, dark, auto.
    themes: [(ThemePreference, CheckMenuItem); 3],
    events: mpsc::Receiver<Action>,
    /// Last state pushed to the menu items, to avoid redundant updates.
    state: Option<(bool, bool, ThemePreference)>,
}

fn item(id: &str, text: &str, accel: Option<(Option<M>, Code)>) -> MenuItem {
    MenuItem::with_id(id, text, true, accel.map(|(m, c)| Accelerator::new(m, c)))
}

const CMD: Option<M> = Some(M::SUPER);

impl MenuBar {
    /// Build the menu bar and install it as the application's main menu.
    /// Must be called on the main thread after the app has launched.
    pub fn install(ctx: &egui::Context) -> Self {
        let cmd_shift = Some(M::SUPER.union(M::SHIFT));

        let about = PredefinedMenuItem::about(
            Some("About TinyWord"),
            Some(AboutMetadata {
                name: Some("TinyWord".into()),
                version: Some(env!("CARGO_PKG_VERSION").into()),
                comments: Some(env!("CARGO_PKG_DESCRIPTION").into()),
                ..Default::default()
            }),
        );
        let app_menu = Submenu::with_items(
            "TinyWord",
            true,
            &[
                &about,
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::hide(Some("Hide TinyWord")),
                &PredefinedMenuItem::hide_others(None),
                &PredefinedMenuItem::show_all(None),
                &PredefinedMenuItem::separator(),
                // Not the predefined Quit: that would skip the unsaved-changes prompt.
                &item("close", "Quit TinyWord", Some((CMD, Code::KeyQ))),
            ],
        )
        .expect("menu");

        let save = item("save", "Save", Some((CMD, Code::KeyS)));
        let save_as = item("save_as", "Save As…", Some((cmd_shift, Code::KeyS)));
        let file_menu = Submenu::with_items(
            "File",
            true,
            &[
                &item("open", "Open…", Some((CMD, Code::KeyO))),
                &PredefinedMenuItem::separator(),
                &item("close", "Close Window", Some((CMD, Code::KeyW))),
                &save,
                &save_as,
            ],
        )
        .expect("menu");

        let edit_menu = Submenu::with_items(
            "Edit",
            true,
            &[
                &item("undo", "Undo", Some((CMD, Code::KeyZ))),
                &item("redo", "Redo", Some((cmd_shift, Code::KeyZ))),
                &PredefinedMenuItem::separator(),
                &item("cut", "Cut", Some((CMD, Code::KeyX))),
                &item("copy", "Copy", Some((CMD, Code::KeyC))),
                &item("paste", "Paste", Some((CMD, Code::KeyV))),
                &item("select_all", "Select All", Some((CMD, Code::KeyA))),
            ],
        )
        .expect("menu");

        let serif = CheckMenuItem::with_id("serif", "Serif Font", true, true, None);
        let sans = CheckMenuItem::with_id("sans", "Sans-serif Font", true, false, None);
        let theme = |id, text, checked| CheckMenuItem::with_id(id, text, true, checked, None);
        let themes = [
            (ThemePreference::Light, theme("theme_light", "Light", false)),
            (ThemePreference::Dark, theme("theme_dark", "Dark", false)),
            (ThemePreference::System, theme("theme_auto", "Auto", true)),
        ];
        let theme_menu =
            Submenu::with_items("Theme", true, &[&themes[0].1, &themes[1].1, &themes[2].1]).expect("menu");
        let view_menu = Submenu::with_items(
            "View",
            true,
            &[
                &item("larger", "Larger Text", Some((CMD, Code::Equal))),
                &item("smaller", "Smaller Text", Some((CMD, Code::Minus))),
                &item("actual_size", "Actual Size", Some((CMD, Code::Digit0))),
                &PredefinedMenuItem::separator(),
                &serif,
                &sans,
                &PredefinedMenuItem::separator(),
                &theme_menu,
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::fullscreen(Some("Enter Full Screen")),
            ],
        )
        .expect("menu");

        let window_menu = Submenu::with_items(
            "Window",
            true,
            &[
                &PredefinedMenuItem::minimize(None),
                &PredefinedMenuItem::maximize(Some("Zoom")),
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::bring_all_to_front(None),
            ],
        )
        .expect("menu");

        let menu = Menu::with_items(&[&app_menu, &file_menu, &edit_menu, &view_menu, &window_menu]).expect("menu");
        menu.init_for_nsapp();
        window_menu.set_as_windows_menu_for_nsapp();

        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            if let Some((_, action)) = ACTIONS.iter().find(|(id, _)| event.id == *id) {
                let _ = tx.send(*action);
                ctx.request_repaint();
            }
        }));

        MenuBar { _menu: menu, save, save_as, serif, sans, themes, events: rx, state: None }
    }

    /// Keep enabled/checked states in sync with the app.
    pub fn sync(&mut self, has_file: bool, serif: bool, theme: ThemePreference) {
        if self.state == Some((has_file, serif, theme)) {
            return;
        }
        self.state = Some((has_file, serif, theme));
        for (value, item) in &self.themes {
            item.set_checked(*value == theme);
        }
        self.save.set_enabled(has_file);
        self.save_as.set_enabled(has_file);
        self.serif.set_checked(serif);
        self.sans.set_checked(!serif);
    }

    /// Menu commands chosen since the last call. Edit commands are injected
    /// into `input` as the equivalent egui events; the rest are returned.
    pub fn take_actions(&self, input: &mut egui::RawInput) -> Vec<Action> {
        let mut actions = Vec::new();
        let key = |key, modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        let cmd = egui::Modifiers::COMMAND | egui::Modifiers::MAC_CMD;
        for action in self.events.try_iter() {
            match action {
                Action::Undo => input.events.push(key(egui::Key::Z, cmd)),
                Action::Redo => input.events.push(key(egui::Key::Z, cmd | egui::Modifiers::SHIFT)),
                Action::SelectAll => input.events.push(key(egui::Key::A, cmd)),
                Action::Cut => input.events.push(egui::Event::Cut),
                Action::Copy => input.events.push(egui::Event::Copy),
                Action::Paste => {
                    if let Ok(text) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                        input.events.push(egui::Event::Paste(text));
                    }
                }
                other => actions.push(other),
            }
        }
        actions
    }
}
