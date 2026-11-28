use std::sync::Mutex;

use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager,
};

use crate::{audio::types::RecordingState, state::SharedState};

/// References to tray menu items that need dynamic text/enabled updates.
///
/// Wrapped in `Mutex` because `MenuItem<Wry>` may not be `Sync` on its own
/// (depends on the underlying muda platform handle). `app.manage()` requires
/// `Send + Sync + 'static`, so the Mutex wrapper is mandatory.
pub struct TrayMenuRefs {
    pub toggle_item: MenuItem<tauri::Wry>,
    pub stop_item: MenuItem<tauri::Wry>,
}

/// Brings the main window to the front, whatever state it is in.
///
/// `set_focus()` alone does nothing on Windows while the window is hidden to the
/// tray (`hide()`) or minimized to the taskbar, so the window is shown and
/// restored first. Each call is a no-op when the window is already in that state.
/// Only the window changes: the recording state is not touched.
pub fn show_main_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// The tray menu's items. `&` comes before the item's access key: Windows
/// underlines that letter, pressing it in the open menu runs the item, and
/// NVDA reads it with the item. Each letter is used once in the menu, the
/// three labels of the recording item included. In English the letters are
/// those of the window's keys (Alt+S, Alt+P, Alt+R, Alt+T, Alt+O).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    ShowHide,
    Start,
    Pause,
    Resume,
    Stop,
    OpenFolder,
    About,
    Quit,
}

impl Item {
    fn label(self, uk: bool) -> &'static str {
        match (self, uk) {
            (Item::ShowHide, false) => "Show / Hide &Window",
            (Item::ShowHide, true) => "По&казати / Сховати вікно",
            (Item::Start, false) => "&Start",
            (Item::Start, true) => "&Старт",
            (Item::Pause, false) => "&Pause",
            (Item::Pause, true) => "&Пауза",
            (Item::Resume, false) => "&Resume",
            (Item::Resume, true) => "Про&довжити",
            (Item::Stop, false) => "S&top",
            (Item::Stop, true) => "&Зупинити",
            (Item::OpenFolder, false) => "&Open Recordings Folder",
            (Item::OpenFolder, true) => "&Відкрити папку записів",
            (Item::About, false) => "&About",
            (Item::About, true) => "Про про&граму",
            (Item::Quit, false) => "&Quit",
            (Item::Quit, true) => "Ви&йти",
        }
    }
}

pub fn setup_tray(app: &AppHandle, language: &str) -> tauri::Result<()> {
    let uk = language == "uk";

    // --- Static items ---
    let show_hide = MenuItem::with_id(
        app,
        "show-hide",
        Item::ShowHide.label(uk),
        true,
        None::<&str>,
    )?;

    // --- Recording controls (dynamic text + enabled) ---
    let toggle_item = MenuItem::with_id(
        app,
        "toggle-recording",
        Item::Start.label(uk),
        true,
        None::<&str>,
    )?;
    let stop_item = MenuItem::with_id(
        app,
        "stop-recording",
        Item::Stop.label(uk),
        false, // disabled when Idle
        None::<&str>,
    )?;

    // --- Utility items ---
    let open_folder = MenuItem::with_id(
        app,
        "open-recordings",
        Item::OpenFolder.label(uk),
        true,
        None::<&str>,
    )?;
    let about_item = MenuItem::with_id(app, "about", Item::About.label(uk), true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", Item::Quit.label(uk), true, None::<&str>)?;

    // --- Separators ---
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let sep3 = PredefinedMenuItem::separator(app)?;

    let menu = Menu::with_items(
        app,
        &[
            &show_hide,
            &sep1,
            &toggle_item,
            &stop_item,
            &sep2,
            &open_folder,
            &about_item,
            &sep3,
            &quit_item,
        ],
    )?;

    let Some(icon) = app.default_window_icon() else {
        log::warn!("No default window icon configured; tray icon not created");
        return Ok(());
    };

    TrayIconBuilder::new()
        .icon(icon.clone())
        .menu(&menu)
        .tooltip("AudioCaptor")
        .on_menu_event(|app, event| {
            handle_menu_event(app, event.id().as_ref());
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .build(app)?;

    // Store refs for dynamic updates. Must be called after build() so the
    // tray icon exists. app.manage() panics if called twice for the same type,
    // but setup_tray() is only called once during app setup.
    app.manage(Mutex::new(TrayMenuRefs {
        toggle_item,
        stop_item,
    }));

    Ok(())
}

fn handle_menu_event(app: &AppHandle, id: &str) {
    match id {
        "show-hide" => {
            if let Some(w) = app.get_webview_window("main") {
                if w.is_visible().unwrap_or(false) {
                    let _ = w.hide();
                } else {
                    show_main_window(app);
                }
            }
        }
        "toggle-recording" => {
            let state = app.state::<SharedState>();
            let rs = state
                .lock()
                .map(|s| s.recording_state.clone())
                .unwrap_or(RecordingState::Idle);
            let result = match rs {
                RecordingState::Idle => crate::do_start_recording(app),
                RecordingState::Recording => crate::do_pause_recording(app),
                RecordingState::Paused => crate::do_resume_recording(app),
            };
            if let Err(e) = result {
                log::error!("Tray toggle-recording failed: {e}");
                if let Ok(s) = app.state::<SharedState>().lock() {
                    crate::play_sound(&s, crate::sounds::SoundKind::Warning);
                }
                show_main_window(app);
            }
        }
        "stop-recording" => {
            if let Err(e) = crate::do_stop_recording(app) {
                log::error!("Tray stop-recording failed: {e}");
            }
        }
        "open-recordings" => {
            if let Err(e) = crate::open_recordings_folder() {
                log::error!("Failed to open the recordings folder from the tray: {e}");
            }
        }
        "about" => {
            show_main_window(app);
            let _ = app.emit("tray-about-requested", ());
        }
        "quit" => {
            let state = app.state::<SharedState>();
            let is_recording = state
                .lock()
                .map(|s| s.recording_state != RecordingState::Idle)
                .unwrap_or(false);
            let is_converting = app
                .try_state::<crate::convert::queue::ConversionQueue>()
                .is_some_and(|queue| queue.is_busy());
            // The window asks first, as it does for its own close button.
            if is_recording || is_converting {
                show_main_window(app);
                let _ = app.emit("tray-quit-requested", ());
            } else {
                app.exit(0);
            }
        }
        _ => {}
    }
}

/// Update tray recording-control toggle label and both items' enabled states
/// after any `RecordingState` change. Call this from `lib.rs` recording functions.
///
/// Reads the cached language from `AppState` instead of hitting disk.
///
/// Silently does nothing if `TrayMenuRefs` is not yet registered or if
/// the mutex is poisoned.
pub fn update_tray_recording_state(
    app: &AppHandle,
    shared: &crate::state::SharedState,
    rec_state: RecordingState,
) {
    let Some(refs) = app.try_state::<Mutex<TrayMenuRefs>>() else {
        return;
    };
    let Ok(refs) = refs.lock() else {
        return;
    };
    let uk = shared.lock().map(|s| s.language == "uk").unwrap_or(false);
    match rec_state {
        RecordingState::Idle => {
            let _ = refs.toggle_item.set_text(Item::Start.label(uk));
            let _ = refs.toggle_item.set_enabled(true);
            let _ = refs.stop_item.set_enabled(false);
        }
        RecordingState::Recording => {
            let _ = refs.toggle_item.set_text(Item::Pause.label(uk));
            let _ = refs.toggle_item.set_enabled(true);
            let _ = refs.stop_item.set_enabled(true);
        }
        RecordingState::Paused => {
            let _ = refs.toggle_item.set_text(Item::Resume.label(uk));
            let _ = refs.toggle_item.set_enabled(true);
            let _ = refs.stop_item.set_enabled(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Item;

    const ALL: [Item; 8] = [
        Item::ShowHide,
        Item::Start,
        Item::Pause,
        Item::Resume,
        Item::Stop,
        Item::OpenFolder,
        Item::About,
        Item::Quit,
    ];

    /// The letter after the one `&` of a label, in lower case.
    fn access_key(label: &str) -> char {
        let mut parts = label.split('&');
        let _before = parts.next();
        let after = parts.next().expect("the label has an access key");
        assert!(parts.next().is_none(), "one access key in {label:?}");
        after
            .chars()
            .next()
            .expect("a letter after &")
            .to_lowercase()
            .next()
            .unwrap()
    }

    #[test]
    fn every_item_has_its_own_access_key_in_both_languages() {
        for uk in [false, true] {
            let mut keys: Vec<char> = ALL.iter().map(|i| access_key(i.label(uk))).collect();
            assert!(keys.iter().all(|k| k.is_alphabetic()), "{keys:?}");
            keys.sort_unstable();
            let count = keys.len();
            keys.dedup();
            assert_eq!(keys.len(), count, "a letter is used twice (uk: {uk})");
        }
    }

    #[test]
    fn english_access_keys_match_the_window_keys() {
        assert_eq!(access_key(Item::Start.label(false)), 's');
        assert_eq!(access_key(Item::Pause.label(false)), 'p');
        assert_eq!(access_key(Item::Resume.label(false)), 'r');
        assert_eq!(access_key(Item::Stop.label(false)), 't');
        assert_eq!(access_key(Item::OpenFolder.label(false)), 'o');
    }
}
