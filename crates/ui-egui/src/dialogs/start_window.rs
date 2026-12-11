//! The Start window: what to do when SoundCraft starts without a session, and File › Start Window….
//!
//! It offers a new session, opening one (the host's session picker, starting in the newest
//! recent folder), the recent sessions and the folders they live in, and carrying on with the
//! empty session. "Remember my choice" stores the choice as Preferences › Operation › At Launch
//! ([`LaunchAction`]), which [`at_launch`] follows on the next start; the same value is
//! `ui.launch` and `ui.set {"launch": …}` for agents and scripts.
//!
//! An earlier run's unsaved work takes precedence: while the recovery offer is up, nothing is
//! opened or shown at launch, so the two never compete.

use super::files::default_dir;
use super::recent;
use crate::SoundApp;
use crate::preferences::LaunchAction;
use crate::theme::{Tokens, bold};
use egui::{Align2, RichText, vec2};
use serde_json::json;
use std::path::{Path, PathBuf};

/// Seconds a folder existence check stays fresh while the window is open.
const EXISTS_TTL: f64 = 3.0;

/// The Start window's state while SoundCraft runs; nothing here is saved.
#[derive(Debug, Default)]
pub struct StartState {
    /// "Remember my choice": the next button pressed becomes the launch action.
    pub remember: bool,
    /// Whether the window was drawn on the previous frame, so its first frame takes the focus.
    shown: bool,
    /// When the recent folders were last checked for existence, which list, and the result.
    folders_checked: Option<(f64, Vec<String>, Vec<bool>)>,
}

impl StartState {
    fn folders_exist(&mut self, folders: &[String], now: f64) -> Vec<bool> {
        let stale = self.folders_checked.as_ref().is_none_or(|(at, list, _)| now - at > EXISTS_TTL || list != folders);
        if stale {
            let exists = folders.iter().map(|f| Path::new(f).is_dir()).collect();
            self.folders_checked = Some((now, folders.to_vec(), exists));
        }
        self.folders_checked.as_ref().map(|(_, _, e)| e.clone()).unwrap_or_default()
    }
}

/// A choice made in the window.
enum Choice {
    New,
    /// Open Session…, starting in this folder (the newest recent one when `None`).
    Open(Option<String>),
    Recent(String),
    Nothing,
}

impl Choice {
    /// The launch action "Remember my choice" stores for this choice.
    fn launch(&self) -> LaunchAction {
        match self {
            Choice::New => LaunchAction::NewSession,
            Choice::Open(_) | Choice::Recent(_) => LaunchAction::OpenLast,
            Choice::Nothing => LaunchAction::Nothing,
        }
    }
}

/// Follows Preferences › Operation › At Launch. `given` is true when the launch already opened
/// something (a session or audio on the command line, the demo), which always wins.
pub fn at_launch(app: &mut SoundApp, given: bool) {
    if given || !app.leftovers.is_empty() {
        return;
    }
    match app.ui.launch {
        LaunchAction::StartWindow => app.ui.show_start_window = true,
        LaunchAction::OpenLast => match app.ui.recent_sessions.iter().find(|p| Path::new(p.as_str()).is_file()).cloned() {
            Some(path) => {
                if !open_session(app, Path::new(&path)) {
                    app.ui.show_start_window = true;
                }
            }
            None => {
                app.ui.status = crate::localization::text("No recent session to open.").into();
                app.ui.show_start_window = true;
            }
        },
        LaunchAction::NewSession => crate::menus::invoke_menu(app, "session.new", "File > New..."),
        LaunchAction::Nothing => {}
    }
}

/// Opens the session at `path`, asking about unsaved changes first. False when it could not be
/// opened (the reason is on the status line).
fn open_session(app: &mut SoundApp, path: &Path) -> bool {
    let text = match super::unicode(path) {
        Ok(text) => text.to_owned(),
        Err(e) => {
            app.ui.status = crate::localization::error_text(&e.to_string());
            return false;
        }
    };
    match super::run_or_ask(app, "session.open", json!({"path": text})) {
        Ok(_) => true,
        Err(e) => {
            app.ui.status = crate::localized_format!("Could not open {path}: {e}", path = text, e = e);
            false
        }
    }
}

/// File › Open Session through the host's session picker, starting in `start` or else the newest
/// recent folder (home when there is none). Returns `None` when the host has no picker (tests,
/// the browser), otherwise whether a session was picked and opened (false when cancelled).
pub fn pick_and_open(app: &mut SoundApp, start: Option<&Path>) -> Option<bool> {
    let pick = app.services.pick_session.as_ref()?;
    let start = start
        .map(Path::to_path_buf)
        .or_else(|| recent::last_folder(&app.ui.recent_folders).map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(default_dir()));
    let picked = pick(&start);
    Some(picked.is_some_and(|p| open_session(app, &p)))
}

/// Draws the Start window while `ui.show_start_window` is set.
pub fn show(app: &mut SoundApp, ctx: &egui::Context) {
    if !app.ui.show_start_window {
        app.start.shown = false;
        return;
    }
    let first_frame = !std::mem::replace(&mut app.start.shown, true);
    let now = ctx.input(|i| i.time);
    let sessions_exist = app.recent_exists(now);
    let folders_exist = app.start.folders_exist(&app.ui.recent_folders, now);
    let t = Tokens::current();
    let mut open = true;
    let mut choice = None;
    egui::Window::new(RichText::new(crate::localization::text("Start")).font(bold(13.0)))
        .id(egui::Id::unique("Start Window"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, vec2(0.0, -40.0))
        .show(ctx, |ui| {
            ui.set_width(480.0);
            ui.horizontal(|ui| {
                let size = vec2(150.0, 28.0);
                let new = ui.add(egui::Button::new(RichText::new(crate::localization::text("New Session…")).strong()).fill(t.accent).min_size(size));
                if first_frame {
                    new.request_focus();
                }
                if new.clicked() {
                    choice = Some(Choice::New);
                }
                if ui.add(egui::Button::new(crate::localization::text("Open Session…")).min_size(size)).clicked() {
                    choice = Some(Choice::Open(None));
                }
                if ui.add(egui::Button::new(crate::localization::text("Continue Without a Session")).min_size(vec2(0.0, 28.0))).clicked() {
                    choice = Some(Choice::Nothing);
                }
            });
            ui.add_space(6.0);
            ui.separator();
            ui.label(RichText::new(crate::localization::text("Recent Sessions")).strong());
            if app.ui.recent_sessions.is_empty() {
                ui.label(RichText::new(crate::localization::text("No Recent Sessions")).color(t.text_dim));
            } else {
                egui::ScrollArea::vertical().id_salt("start_recent_sessions").max_height(220.0).show(ui, |ui| {
                    for (i, path) in app.ui.recent_sessions.iter().enumerate() {
                        let here = sessions_exist.get(i).copied().unwrap_or(true);
                        let text = if here { recent::label(path) } else { crate::localized_format!("{}  (missing)", recent::label(path)) };
                        let button = egui::Button::new(text).frame(false).min_size(vec2(ui.available_width(), 22.0));
                        let r = ui
                            .add_enabled(here, button)
                            .on_hover_text(path.as_str())
                            .on_disabled_hover_text(crate::localized_format!("{path}\nnot found", path = path));
                        if r.clicked() {
                            choice = Some(Choice::Recent(path.clone()));
                        }
                    }
                });
            }
            let folders: Vec<(usize, &String)> =
                app.ui.recent_folders.iter().enumerate().filter(|(i, _)| folders_exist.get(*i).copied().unwrap_or(true)).collect();
            if !folders.is_empty() {
                ui.add_space(6.0);
                ui.label(RichText::new(crate::localization::text("Recent Folders")).strong());
                for (_, folder) in folders.into_iter().take(5) {
                    let name = Path::new(folder.as_str()).file_name().and_then(std::ffi::OsStr::to_str).unwrap_or(folder.as_str());
                    let text = crate::localized_format!("Open from “{name}”…", name = name);
                    let button = egui::Button::new(text).frame(false).min_size(vec2(ui.available_width(), 22.0));
                    if ui.add(button).on_hover_text(folder.as_str()).clicked() {
                        choice = Some(Choice::Open(Some(folder.clone())));
                    }
                }
            }
            ui.add_space(6.0);
            ui.separator();
            ui.checkbox(&mut app.start.remember, crate::localization::text("Remember my choice at launch"));
            ui.label(RichText::new(crate::localization::text("You can change it in Preferences › Operation › At Launch.")).small().color(t.text_dim));
        });
    if !open || (choice.is_none() && app.dialogs.open.is_none() && crate::framework::escape_pressed(ctx)) {
        app.ui.show_start_window = false;
        return;
    }
    let Some(choice) = choice else { return };
    if app.start.remember && app.ui.launch != choice.launch() {
        app.ui.launch = choice.launch();
        // Saved straight away, like the recent list.
        app.recent_changed = true;
    }
    let close = match choice {
        Choice::New => {
            crate::menus::invoke_menu(app, "session.new", "File > New...");
            true
        }
        Choice::Open(start) => match pick_and_open(app, start.as_deref().map(Path::new)) {
            Some(opened) => opened,
            None => {
                crate::menus::invoke_menu(app, "session.open", "File > Open > Session...");
                if let (Some(start), Some(super::Dialog::PathPrompt { path, .. })) = (start, app.dialogs.open.as_mut()) {
                    *path = start;
                }
                true
            }
        },
        Choice::Recent(path) => open_session(app, Path::new(&path)),
        Choice::Nothing => true,
    };
    if close {
        app.ui.show_start_window = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Services;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn app() -> SoundApp {
        SoundApp::new(soundcraft_engine::Engine::default(), None, Services::default())
    }

    #[test]
    fn launch_actions_round_trip_through_their_ids() {
        for action in LaunchAction::ALL {
            assert_eq!(LaunchAction::parse(action.id()), Some(action));
            assert_eq!(serde_json::to_value(action).unwrap(), json!(action.id()), "stored as `ui.launch` takes it");
        }
        assert_eq!(LaunchAction::parse("dashboard"), None);
    }

    #[test]
    fn older_ui_json_shows_the_start_window_and_never_saves_it_open() {
        let ui: crate::UiState = serde_json::from_str("{}").unwrap();
        assert_eq!(ui.launch, LaunchAction::StartWindow);
        let mut ui = ui;
        ui.show_start_window = true;
        assert!(serde_json::to_value(&ui).unwrap().get("show_start_window").is_none());
    }

    #[test]
    fn launch_follows_the_preference_unless_something_was_given() {
        let mut a = app();
        at_launch(&mut a, true);
        assert!(!a.ui.show_start_window, "a session or file on the command line wins");
        at_launch(&mut a, false);
        assert!(a.ui.show_start_window);

        let mut a = app();
        a.ui.launch = LaunchAction::Nothing;
        at_launch(&mut a, false);
        assert!(!a.ui.show_start_window && a.dialogs.open.is_none());

        let mut a = app();
        a.ui.launch = LaunchAction::NewSession;
        at_launch(&mut a, false);
        assert_eq!(a.dialogs.open_name(), Some("new_session"));
    }

    /// With nothing left to open, Open the Last Session falls back to the Start window and says why.
    #[test]
    fn open_last_with_no_session_left_shows_the_start_window() {
        let mut a = app();
        a.ui.launch = LaunchAction::OpenLast;
        a.ui.recent_sessions = vec!["/nowhere/gone.scraft".into()];
        at_launch(&mut a, false);
        assert!(a.ui.show_start_window);
        assert!(!a.ui.status.is_empty());
    }

    #[test]
    fn open_last_opens_the_newest_session_that_exists() {
        let dir = std::env::temp_dir().join(format!("soundcraft-start-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Last.scraft");
        let mut saver = soundcraft_engine::Engine::default();
        soundcraft_engine::io::save_session(&mut saver, path.to_str().unwrap()).unwrap();
        let mut a = app();
        a.ui.launch = LaunchAction::OpenLast;
        a.ui.recent_sessions = vec!["/nowhere/gone.scraft".into(), path.to_str().unwrap().into()];
        at_launch(&mut a, false);
        assert_eq!(a.engine.path.as_deref(), path.to_str());
        assert!(!a.ui.show_start_window);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unsaved_work_from_an_earlier_run_takes_precedence() {
        let mut a = app();
        a.leftovers.push(soundcraft_engine::autosave::Leftover {
            dir: PathBuf::from("/x"),
            name: "a".into(),
            origin: None,
            saved: std::time::SystemTime::now(),
            recording: false,
        });
        at_launch(&mut a, false);
        assert!(!a.ui.show_start_window);
    }

    /// The picker starts in the newest recent folder that still exists, and home without one.
    #[test]
    fn the_session_picker_starts_in_the_newest_existing_folder() {
        let started = Rc::new(RefCell::new(Vec::new()));
        let seen = started.clone();
        let services = Services {
            pick_session: Some(Box::new(move |start: &Path| {
                seen.borrow_mut().push(start.to_path_buf());
                None
            })),
            ..Services::default()
        };
        let mut a = SoundApp::new(soundcraft_engine::Engine::default(), None, services);
        let tmp = std::env::temp_dir();
        a.ui.recent_folders = vec!["/nowhere/at/all".into(), tmp.to_str().unwrap().into()];
        assert_eq!(pick_and_open(&mut a, None), Some(false), "cancelled");
        a.ui.recent_folders.clear();
        let _ = pick_and_open(&mut a, None);
        assert_eq!(*started.borrow(), [tmp, PathBuf::from(default_dir())]);
        assert_eq!(pick_and_open(&mut app(), None), None, "no picker in the host");
    }
}
