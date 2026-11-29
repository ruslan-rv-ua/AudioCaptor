pub mod audio;
pub mod convert;
pub mod device_monitor;
pub mod hotkey;
pub mod portable;
pub mod profiles;
pub mod settings;
pub mod sounds;
pub mod state;
pub mod tray;
#[cfg(windows)]
mod webview;

use audio::capture;
use audio::mixer::{self, MixerConfig};
use audio::types::{AudioCommand, AudioDevice, OutputFormat, OutputMode, RecordingState};
use audio::writer::{RecordedFile, WavOutputWriter};
use convert::queue::{ConversionQueue, QueueEvents, Queued, Status};
use state::SharedState;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{Emitter, Manager};
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::SystemInformation::GetLocalTime;

#[tauri::command]
fn load_settings() -> settings::Settings {
    settings::read_settings()
}

/// Where the old `settings.json` is kept, if it could not be read at startup.
/// Returned once: the window shows the message and the notice is cleared.
#[tauri::command]
fn take_settings_notice(state: tauri::State<'_, SharedState>) -> Option<String> {
    state.lock().ok().and_then(|mut s| s.settings_notice.take())
}

#[tauri::command]
fn save_settings(
    state: tauri::State<'_, SharedState>,
    settings: settings::Settings,
) -> Result<(), String> {
    if let Ok(mut s) = state.lock() {
        s.language = settings.language.clone();
    }
    settings::write_settings(&settings).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_audio_devices() -> Vec<AudioDevice> {
    match audio::devices::list_all_devices() {
        Ok(devices) => devices,
        Err(e) => {
            log::error!("Failed to enumerate audio devices: {}", e);
            vec![]
        }
    }
}

#[tauri::command]
fn refresh_devices() -> Vec<AudioDevice> {
    get_audio_devices()
}

#[tauri::command]
fn start_recording(
    state: tauri::State<'_, SharedState>,
    app: tauri::AppHandle,
    mic_id: Option<String>,
    loopback_id: Option<String>,
    mode: OutputMode,
    sample_rate: u32,
) -> Result<(), String> {
    start_recording_inner(&app, &state, mic_id, loopback_id, mode, sample_rate)?;
    tray::update_tray_recording_state(&app, &state, RecordingState::Recording);
    Ok(())
}

fn start_recording_inner(
    app: &tauri::AppHandle,
    state: &SharedState,
    mic_id: Option<String>,
    loopback_id: Option<String>,
    mode: OutputMode,
    sample_rate: u32,
) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;

    if s.recording_state != RecordingState::Idle {
        return Err("Already recording".into());
    }

    // Validate devices for the selected mode (FR3.13)
    if mode.needs_mic() && mic_id.is_none() {
        return Err("DEVICE_NOT_FOUND: Microphone device required for this mode".into());
    }
    if mode.needs_loopback() && loopback_id.is_none() {
        return Err("DEVICE_NOT_FOUND: Loopback device required for this mode".into());
    }

    // Get active profile for output path and filenames
    let settings = settings::read_settings();
    let profile = settings
        .profiles
        .iter()
        .find(|p| p.id == settings.active_profile_id)
        .cloned()
        .unwrap_or_default();

    // SAFETY: GetLocalTime takes no arguments and only fills the struct it returns.
    let now = unsafe { GetLocalTime() };
    let timestamp = format_timestamp(&now);
    let started = tag_time(&now);
    let base_dir = portable::data_dir().map_err(|e| e.to_string())?;
    let output_dir = full_folder_path(&base_dir, &profile.output_folder);
    std::fs::create_dir_all(&output_dir).map_err(|e| e.to_string())?;

    // Play notification sound BEFORE starting capture so it isn't recorded.
    // The mixer's warmup_discard_ms handles any residual audio that the WASAPI
    // render pipeline delivers after rodio's sink finishes.
    play_sound_blocking(&s, sounds::SoundKind::Start);

    // Start capture threads as needed
    let (mic_handle, mic_consumer) = if let Some(ref id) = mic_id {
        if mode.needs_mic() {
            let (handle, consumer) = capture::start_mic_capture(id).map_err(|e| e.to_string())?;
            (Some(handle), Some(consumer))
        } else {
            (None, None)
        }
    } else {
        (None, None)
    };

    let (loopback_handle, loopback_consumer) = if let Some(ref id) = loopback_id {
        if mode.needs_loopback() {
            let (handle, consumer) =
                capture::start_loopback_capture(id).map_err(|e| e.to_string())?;
            (Some(handle), Some(consumer))
        } else {
            (None, None)
        }
    } else {
        (None, None)
    };

    // Determine output channels (stereo)
    let channels = 2u16;

    // The WAV file(s) of the mode: their names start with the names the
    // profile gives them.
    let (first, second) = file_names(&mode, &profile);
    let path_of = |name: &str| output_dir.join(format!("{name}_{timestamp}.wav"));
    let open = |name: &str| -> Result<Box<dyn audio::writer::OutputWriter>, String> {
        Ok(Box::new(
            WavOutputWriter::new(path_of(name), sample_rate, channels)
                .map_err(|e| e.to_string())?,
        ))
    };
    let writer = open(first)?;
    let secondary_writer = second.map(open).transpose()?;
    // What each file is tagged with once it is converted (TASK-54).
    let recording_tags: Vec<_> = std::iter::once(first)
        .chain(second)
        .map(|name| {
            let label = second.is_some().then_some(name);
            (
                path_of(name),
                convert::tags::Tags::new(&profile.name, &started, label),
            )
        })
        .collect();

    // Create command channel
    let (tx, rx) = crossbeam_channel::bounded::<AudioCommand>(32);

    // Determine sample rates from capture handles
    let mic_sr = mic_handle
        .as_ref()
        .map(|h| h.sample_rate)
        .unwrap_or(sample_rate);
    let loop_sr = loopback_handle
        .as_ref()
        .map(|h| h.sample_rate)
        .unwrap_or(sample_rate);

    let mic_ch = mic_handle.as_ref().map(|h| h.channels).unwrap_or(2);
    let loop_ch = loopback_handle.as_ref().map(|h| h.channels).unwrap_or(2);

    // Start mixer thread
    let mixer_config = MixerConfig {
        mic_consumer,
        loopback_consumer,
        mic_sample_rate: mic_sr,
        loopback_sample_rate: loop_sr,
        mic_channels: mic_ch,
        loopback_channels: loop_ch,
        target_sample_rate: sample_rate,
        target_channels: channels,
        output_mode: mode.clone(),
        mic_volume: s.mic_volume,
        loopback_volume: s.loopback_volume,
        writer,
        secondary_writer,
        command_rx: rx,
        // Give the mixer time to flush any residual notification sound that
        // the WASAPI render pipeline may still deliver to the loopback capture
        // after rodio's sink reports completion.
        warmup_discard_ms: 300,
    };

    let mixer_handle = mixer::start_mixer(mixer_config).map_err(|e| e.to_string())?;

    // Update state
    s.recording_state = RecordingState::Recording;
    s.recording_start_time = Some(std::time::Instant::now());
    s.paused_duration = std::time::Duration::ZERO;
    s.pause_start_time = None;
    s.output_mode = mode;
    s.recording_format = profile.format();
    s.recording_tags = recording_tags;
    s.recording_mic_id = mic_id.clone();
    s.recording_loopback_id = loopback_id.clone();
    s.mic_capture = mic_handle;
    s.loopback_capture = loopback_handle;
    s.mixer = Some(mixer_handle);
    s.command_tx = Some(tx);

    // Clone the Arc for the state emitter thread
    let state_arc = Arc::clone(state);
    let emitter_flag = s.emitter_running.clone();
    let app_clone = app.clone();
    drop(s); // release lock before spawning

    if emitter_flag
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        std::thread::Builder::new()
            .name("state-emitter".into())
            .spawn(move || {
                state_event_loop(app_clone, state_arc, emitter_flag);
            })
            .map_err(|e| e.to_string())?;
    }

    log::info!("Recording started");
    Ok(())
}

/// The names a profile gives the files of a mode: the first file's and, in a
/// mode that writes two, the second's.
fn file_names<'a>(
    mode: &OutputMode,
    profile: &'a profiles::RecordingProfile,
) -> (&'a str, Option<&'a str>) {
    let (mic, loopback, mix) = (
        profile.mic_filename.as_str(),
        profile.loopback_filename.as_str(),
        profile.mix_filename.as_str(),
    );
    match mode {
        OutputMode::MixPlusMicrophone => (mix, Some(mic)),
        OutputMode::MixPlusLoopback => (mix, Some(loopback)),
        OutputMode::SeparateFiles => (mic, Some(loopback)),
        OutputMode::Microphone => (mic, None),
        OutputMode::Loopback => (loopback, None),
        OutputMode::Mix => (mix, None),
    }
}

/// Formats a date and time as `YYYY-MM-DD hh:mm`, the title tag of a
/// converted recording.
fn tag_time(t: &SYSTEMTIME) -> String {
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute
    )
}

/// Formats a date and time as `YYYY-MM-DD_hh-mm-ss` (strftime
/// `%Y-%m-%d_%H-%M-%S`), the timestamp in recording file names.
fn format_timestamp(t: &SYSTEMTIME) -> String {
    format!(
        "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

/// Formats a date and time as `[YYYY-MM-DD][hh:mm:ss]`, the start of every
/// line in the app's log (the layout of `tauri-plugin-log`).
fn log_time(t: &SYSTEMTIME) -> String {
    format!(
        "[{:04}-{:02}-{:02}][{:02}:{:02}:{:02}]",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

#[tauri::command]
fn pause_recording(
    state: tauri::State<'_, SharedState>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    pause_recording_inner(&state)?;
    tray::update_tray_recording_state(&app, &state, RecordingState::Paused);
    Ok(())
}

fn pause_recording_inner(state: &SharedState) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    if s.recording_state != RecordingState::Recording {
        return Err("Not recording".into());
    }
    if let Some(ref tx) = s.command_tx {
        tx.send(AudioCommand::Pause).map_err(|e| e.to_string())?;
    }
    s.recording_state = RecordingState::Paused;
    play_sound(&s, sounds::SoundKind::Pause);
    s.pause_start_time = Some(std::time::Instant::now());
    log::info!("Recording paused");
    Ok(())
}

#[tauri::command]
fn resume_recording(
    state: tauri::State<'_, SharedState>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    resume_recording_inner(&state)?;
    tray::update_tray_recording_state(&app, &state, RecordingState::Recording);
    Ok(())
}

fn resume_recording_inner(state: &SharedState) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    if s.recording_state != RecordingState::Paused {
        return Err("Not paused".into());
    }
    // Play notification sound BEFORE resuming mixer so it isn't recorded.
    // The mixer's pending-resume drain detection handles any residual sound
    // data that the loopback capture delivers after rodio's sink finishes.
    play_sound_blocking(&s, sounds::SoundKind::Start);
    if let Some(ref tx) = s.command_tx {
        tx.send(AudioCommand::Resume).map_err(|e| e.to_string())?;
    }
    // Accumulate paused time
    if let Some(pause_start) = s.pause_start_time.take() {
        s.paused_duration += pause_start.elapsed();
    }
    s.recording_state = RecordingState::Recording;
    log::info!("Recording resumed");
    Ok(())
}

/// Returns what happens to the recording next: how many of its files are
/// converted to the profile's format (none for WAV).
#[tauri::command]
fn stop_recording(
    state: tauri::State<'_, SharedState>,
    app: tauri::AppHandle,
) -> Result<Queued, String> {
    stop_and_convert(&app, &state)
}

/// Stops the recording, queues its files for conversion when the profile asks
/// for a compressed format, and tells the window and the tray.
fn stop_and_convert(app: &tauri::AppHandle, state: &SharedState) -> Result<Queued, String> {
    let (files, format) = stop_recording_inner(state)?;
    let queued = match app.try_state::<ConversionQueue>() {
        Some(queue) => queue.enqueue(
            files
                .into_iter()
                .map(|(file, tags)| convert::Job::new(file, format, tags)),
        ),
        None => Queued::default(),
    };
    let _ = app.emit(
        "recording-state-changed",
        serde_json::json!({
            "state": "Idle",
            "durationMs": 0,
            "conversion": queued,
        }),
    );
    tray::update_tray_recording_state(app, state, RecordingState::Idle);
    Ok(queued)
}

/// A file the recording wrote, with what it is tagged with once converted.
type TaggedFile = (RecordedFile, convert::tags::Tags);

/// Stops the recording and returns the files it wrote with their tags, and
/// the format the profile wants them in.
fn stop_recording_inner(state: &SharedState) -> Result<(Vec<TaggedFile>, OutputFormat), String> {
    // Extract handles and reset state under the lock
    let (mic_handle, loopback_handle, mixer_handle, command_tx, format, mut tags) = {
        let mut s = state.lock().map_err(|e| e.to_string())?;
        if s.recording_state == RecordingState::Idle {
            return Err("Not recording".into());
        }

        // Accumulate any in-progress pause duration
        if let Some(p) = s.pause_start_time.take() {
            s.paused_duration += p.elapsed();
        }

        // Reset state
        s.recording_state = RecordingState::Idle;
        play_sound(&s, sounds::SoundKind::Stop);
        s.recording_start_time = None;
        s.paused_duration = std::time::Duration::ZERO;
        s.pause_start_time = None;
        s.emitter_running.store(false, Ordering::SeqCst);
        s.recording_mic_id = None;
        s.recording_loopback_id = None;

        // Extract handles
        (
            s.mic_capture.take(),
            s.loopback_capture.take(),
            s.mixer.take(),
            s.command_tx.take(),
            std::mem::take(&mut s.recording_format),
            std::mem::take(&mut s.recording_tags),
        )
    }; // lock released here

    // Send stop command to mixer before joining (outside the lock)
    if let Some(ref tx) = command_tx {
        let _ = tx.send(AudioCommand::Stop);
    }

    // Stop threads outside the lock to avoid holding mutex during join
    if let Some(mut h) = mic_handle {
        h.stop();
    }
    if let Some(mut h) = loopback_handle {
        h.stop();
    }
    // The mixer finishes the WAV files before it returns them.
    let files = mixer_handle.map(|mut h| h.stop()).unwrap_or_default();
    let files = files
        .into_iter()
        .map(|file| {
            let at = tags.iter().position(|(path, _)| *path == file.path);
            let file_tags = at.map(|at| tags.swap_remove(at).1).unwrap_or_default();
            (file, file_tags)
        })
        .collect();

    log::info!("Recording stopped");
    Ok((files, format))
}

// --- Public do_* functions for hotkey module ---

pub fn do_start_recording(app: &tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<SharedState>();
    let settings = settings::read_settings();
    let mic_id = settings.selected_mic;
    let loopback_id = settings.selected_loopback;

    // Get params from active profile
    let profile = settings
        .profiles
        .iter()
        .find(|p| p.id == settings.active_profile_id)
        .cloned()
        .unwrap_or_default();

    start_recording_inner(
        app,
        &state,
        mic_id,
        loopback_id,
        profile.output_mode,
        profile.sample_rate,
    )?;
    tray::update_tray_recording_state(app, &state, RecordingState::Recording);
    Ok(())
}

pub fn do_pause_recording(app: &tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<SharedState>();
    pause_recording_inner(&state)?;
    tray::update_tray_recording_state(app, &state, RecordingState::Paused);
    Ok(())
}

pub fn do_resume_recording(app: &tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<SharedState>();
    resume_recording_inner(&state)?;
    tray::update_tray_recording_state(app, &state, RecordingState::Recording);
    Ok(())
}

pub fn do_stop_recording(app: &tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<SharedState>();
    stop_and_convert(app, &state).map(|_| ())
}

#[tauri::command]
fn set_mic_volume(state: tauri::State<'_, SharedState>, volume: f32) {
    let volume = volume.clamp(0.0, 4.0);
    if let Ok(mut s) = state.lock() {
        s.mic_volume = volume;
        if let Some(ref tx) = s.command_tx {
            let _ = tx.send(AudioCommand::SetMicVolume(volume));
        }
    }
}

#[tauri::command]
fn set_loopback_volume(state: tauri::State<'_, SharedState>, volume: f32) {
    let volume = volume.clamp(0.0, 4.0);
    if let Ok(mut s) = state.lock() {
        s.loopback_volume = volume;
        if let Some(ref tx) = s.command_tx {
            let _ = tx.send(AudioCommand::SetLoopbackVolume(volume));
        }
    }
}

#[tauri::command]
fn set_sound_enabled(state: tauri::State<'_, SharedState>, enabled: bool) {
    if let Ok(mut s) = state.lock() {
        s.sounds_enabled = enabled;
    }
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

/// How many recordings the last run left to convert. Answered once: the window
/// says that it is finishing them, then calls `start_conversions`.
#[tauri::command]
fn conversions_left_over(queue: tauri::State<'_, ConversionQueue>) -> usize {
    queue.take_left_over()
}

/// The window listens to the conversion events now, so conversions may run.
#[tauri::command]
fn start_conversions(queue: tauri::State<'_, ConversionQueue>) {
    queue.start();
}

/// Passes what the conversion queue reports on to the window.
struct QueueToWindow(tauri::AppHandle);

impl QueueEvents for QueueToWindow {
    fn status(&self, status: &Status) {
        let _ = self.0.emit("conversion-status", status);
    }

    fn converted(&self, _job: &convert::Job, _output: &std::path::Path) {}

    fn failed(&self, job: &convert::Job, error: &convert::ConvertError) {
        if let Ok(s) = self.0.state::<SharedState>().lock() {
            // Not while a recording runs: the sound would end up in it, and the
            // app keeps its own sounds out of recordings. The window still
            // shows the message.
            if s.recording_state != RecordingState::Recording {
                play_sound(&s, sounds::SoundKind::Warning);
            }
        }
        let _ = self.0.emit(
            "conversion-failed",
            serde_json::json!({
                "wav": job.wav.display().to_string(),
                "format": job.format.family(),
                // Windows lacks the encoder (an N edition without the Media
                // Feature Pack): the window says how to get it.
                "noEncoder": *error == convert::ConvertError::NoEncoder,
            }),
        );
    }
}

#[tauri::command]
fn set_hotkey(app: tauri::AppHandle, shortcut: String) -> Result<(), String> {
    hotkey::register(&app, &shortcut).inspect_err(|e| log::warn!("Hotkey not set: {e}"))
}

#[tauri::command]
fn unregister_hotkey(app: tauri::AppHandle) -> Result<(), String> {
    hotkey::unregister(&app)
}

#[tauri::command]
fn cmd_list_profiles() -> Vec<profiles::RecordingProfile> {
    let settings = settings::read_settings();
    settings.profiles
}

#[tauri::command]
fn cmd_save_profile(profile: profiles::RecordingProfile) -> Result<(), String> {
    let mut settings = settings::read_settings();
    profiles::save_profile(&mut settings.profiles, profile)?;
    settings::write_settings(&settings).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn cmd_delete_profile(id: String) -> Result<String, String> {
    let mut settings = settings::read_settings();
    profiles::delete_profile(&mut settings.profiles, &id)?;
    let new_active = if settings.active_profile_id == id {
        settings.profiles[0].id.clone()
    } else {
        settings.active_profile_id.clone()
    };
    settings.active_profile_id = new_active.clone();
    settings::write_settings(&settings).map_err(|e| e.to_string())?;
    Ok(new_active)
}

#[tauri::command]
fn cmd_select_profile(state: tauri::State<'_, SharedState>, id: String) -> Result<(), String> {
    let mut settings = settings::read_settings();
    if !settings.profiles.iter().any(|p| p.id == id) {
        return Err(format!("Profile not found: {id}"));
    }
    settings.active_profile_id = id.clone();
    settings::write_settings(&settings).map_err(|e| e.to_string())?;

    if let Some(profile) = settings.profiles.iter().find(|p| p.id == id) {
        let mut s = state.lock().map_err(|e| e.to_string())?;
        s.mic_volume = profile.mic_volume;
        s.loopback_volume = profile.loopback_volume;
        s.active_profile_id = id;
    }
    Ok(())
}

#[tauri::command]
fn cmd_get_active_profile() -> Result<profiles::RecordingProfile, String> {
    let settings = settings::read_settings();
    settings
        .profiles
        .iter()
        .find(|p| p.id == settings.active_profile_id)
        .cloned()
        .ok_or_else(|| "Active profile not found".into())
}

/// Opens the active profile's recordings folder in Explorer, creating it
/// first if it is not there yet. The tray menu and the window (its button and
/// Alt+O) both open it this way.
pub fn open_recordings_folder() -> Result<(), String> {
    let settings = settings::read_settings();
    let profile = settings
        .profiles
        .iter()
        .find(|p| p.id == settings.active_profile_id)
        .cloned()
        .unwrap_or_default();
    let base = portable::data_dir().map_err(|e| e.to_string())?;
    let dir = base.join(&profile.output_folder);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer.exe")
        .arg(&dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn cmd_open_recordings_folder() -> Result<(), String> {
    open_recordings_folder()
        .inspect_err(|e| log::error!("Failed to open the recordings folder: {e}"))
}

/// The full path of a profile's recordings folder, as recording resolves it:
/// a relative folder (the default `Recordings`) lies in the data folder, and
/// an absolute one stays as it is. The profile keeps the folder unchanged.
fn full_folder_path(base: &std::path::Path, folder: &std::path::Path) -> std::path::PathBuf {
    base.join(folder)
}

#[tauri::command]
fn cmd_full_folder_path(folder: String) -> Result<String, String> {
    let base = portable::data_dir().map_err(|e| e.to_string())?;
    Ok(full_folder_path(&base, std::path::Path::new(&folder))
        .display()
        .to_string())
}

#[tauri::command]
fn get_recordings_dir() -> String {
    portable::data_dir()
        .map(|p| p.join("Recordings").to_string_lossy().into_owned())
        .unwrap_or_else(|_| "Recordings".to_string())
}

pub fn play_sound(state: &state::AppState, kind: sounds::SoundKind) {
    if state.sounds_enabled {
        if let Some(ref engine) = state.sound_engine {
            engine.play(kind);
        }
    }
}

fn play_sound_blocking(state: &state::AppState, kind: sounds::SoundKind) {
    if state.sounds_enabled {
        if let Some(ref engine) = state.sound_engine {
            engine.play_blocking(kind);
        }
    }
}

/// Background thread that emits recording state events at ~4 Hz.
fn state_event_loop(app: tauri::AppHandle, state: SharedState, running: Arc<AtomicBool>) {
    loop {
        std::thread::sleep(std::time::Duration::from_millis(250));

        if !running.load(Ordering::SeqCst) {
            break;
        }

        let payload = {
            let s = match state.lock() {
                Ok(s) => s,
                Err(_) => break,
            };

            if s.recording_state == RecordingState::Idle {
                break;
            }

            serde_json::json!({
                "state": format!("{:?}", s.recording_state),
                "durationMs": s.duration_ms(),
            })
        }; // lock released before emit

        let _ = app.emit("recording-state-changed", payload);
    }
    running.store(false, Ordering::SeqCst);
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        // A second launch (Start menu shortcut, pinned taskbar icon, the exe
        // itself) brings the running window to the front, also from the tray.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main_window(app);
        }))
        // The log goes to AudioCaptor-data/logs and to the console (seen only in
        // `just dev`). `targets` replaces the plugin's default targets: `target`
        // would add to them, and the default `LogDir` writes a second log to
        // %LOCALAPPDATA%, outside the portable data folder (decision-1).
        // The app logs at info, warn and error; below Info the log filled up
        // with TRACE and DEBUG lines from the wasapi crate.
        .plugin(
            tauri_plugin_log::Builder::new()
                .targets([
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Stdout),
                    tauri_plugin_log::Target::new(tauri_plugin_log::TargetKind::Folder {
                        path: portable::data_dir().unwrap_or_default().join("logs"),
                        file_name: Some("audiocaptor".into()),
                    }),
                ])
                .level(log::LevelFilter::Info)
                .max_file_size(1_000_000)
                // The plugin stamps lines in UTC; its `UseLocal` setting also
                // swaps the level and module name and falls back to UTC on
                // error. This keeps the plugin's line layout and takes the
                // time from the Windows clock, as recording file names do.
                .format(|out, message, record| {
                    // SAFETY: GetLocalTime takes no arguments and only fills the struct it returns.
                    let now = unsafe { GetLocalTime() };
                    out.finish(format_args!(
                        "{}[{}][{}] {}",
                        log_time(&now),
                        record.target(),
                        record.level(),
                        message
                    ))
                })
                .build(),
        )
        .manage(std::sync::Arc::new(std::sync::Mutex::new(
            state::AppState::default(),
        )))
        .setup(|app| {
            portable::ensure_dirs().map_err(|e| e.to_string())?;

            let loaded = settings::read_settings_at_startup();
            let settings = loaded.settings;
            if loaded.write_back {
                let _ = settings::write_settings(&settings); // persist migration if version was bumped
            }
            if let Ok(mut s) = app.state::<SharedState>().lock() {
                match sounds::SoundEngine::new() {
                    Ok(engine) => s.sound_engine = Some(engine),
                    Err(e) => log::warn!("Sound engine init failed: {e}"),
                }
                s.sounds_enabled = settings.sound_enabled;
                if let Some(profile) = settings
                    .profiles
                    .iter()
                    .find(|p| p.id == settings.active_profile_id)
                {
                    s.mic_volume = profile.mic_volume;
                    s.loopback_volume = profile.loopback_volume;
                }
                s.active_profile_id = settings.active_profile_id.clone();
                s.language = settings.language.clone();
                if let Some(kept_at) = loaded.unreadable_kept_at {
                    s.settings_notice = Some(kept_at.display().to_string());
                    play_sound(&s, sounds::SoundKind::Warning);
                }
            }

            // Recordings the last run left to convert are in the queue from here
            // on; they are converted once the window calls `start_conversions`.
            app.manage(ConversionQueue::open(
                portable::data_dir().map_err(|e| e.to_string())?,
                QueueToWindow(app.handle().clone()),
            ));

            // Register global hotkey (only if one is configured)
            if let Some(ref hk) = settings.hotkey {
                if let Err(e) = hotkey::register(app.handle(), hk) {
                    log::error!("Failed to register hotkey: {e}");
                }
            }

            // Start device monitor
            match device_monitor::start_device_monitor(app.handle().clone()) {
                Ok(handle) => {
                    if let Ok(mut s) = app.state::<SharedState>().lock() {
                        s.device_monitor = Some(handle);
                    }
                }
                Err(e) => log::error!("Failed to start device monitor: {e}"),
            }

            #[cfg(windows)]
            webview::disable_browser_features(app.handle());

            // Set up system tray icon
            if let Err(e) = tray::setup_tray(app.handle(), &settings.language) {
                log::error!("Failed to set up tray icon: {e}");
            }

            log::info!("AudioCaptor started");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            load_settings,
            take_settings_notice,
            save_settings,
            get_audio_devices,
            refresh_devices,
            start_recording,
            pause_recording,
            resume_recording,
            stop_recording,
            set_mic_volume,
            set_loopback_volume,
            set_sound_enabled,
            set_hotkey,
            unregister_hotkey,
            cmd_list_profiles,
            cmd_save_profile,
            cmd_delete_profile,
            cmd_select_profile,
            cmd_get_active_profile,
            get_recordings_dir,
            cmd_open_recordings_folder,
            cmd_full_folder_path,
            quit_app,
            conversions_left_over,
            start_conversions,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            // Every way out of the app ends here. The file being converted stays
            // a WAV, its temporary file is removed, and the queue file keeps
            // what is left for the next start.
            if let tauri::RunEvent::Exit = event {
                if let Some(queue) = app.try_state::<ConversionQueue>() {
                    queue.shutdown();
                }
                log::info!("AudioCaptor closed");
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_folder_path_resolves_a_relative_folder_in_the_data_folder() {
        let base = std::path::Path::new(r"D:\Apps\AudioCaptor\AudioCaptor-data");
        assert_eq!(
            full_folder_path(base, std::path::Path::new("Recordings")),
            std::path::PathBuf::from(r"D:\Apps\AudioCaptor\AudioCaptor-data\Recordings")
        );
    }

    #[test]
    fn full_folder_path_keeps_an_absolute_folder() {
        let base = std::path::Path::new(r"D:\Apps\AudioCaptor\AudioCaptor-data");
        assert_eq!(
            full_folder_path(base, std::path::Path::new(r"E:\Записи\Лекції")),
            std::path::PathBuf::from(r"E:\Записи\Лекції")
        );
    }

    #[test]
    fn timestamp_keeps_the_file_name_format() {
        // Every field is zero-padded; milliseconds are left out.
        let early = SYSTEMTIME {
            wYear: 2026,
            wMonth: 1,
            wDay: 5,
            wHour: 7,
            wMinute: 8,
            wSecond: 9,
            wMilliseconds: 987,
            ..Default::default()
        };
        assert_eq!(format_timestamp(&early), "2026-01-05_07-08-09");

        let late = SYSTEMTIME {
            wYear: 2026,
            wMonth: 12,
            wDay: 31,
            wHour: 23,
            wMinute: 59,
            wSecond: 59,
            ..Default::default()
        };
        assert_eq!(format_timestamp(&late), "2026-12-31_23-59-59");
    }

    #[test]
    fn tag_time_is_the_minute_the_recording_started() {
        let t = SYSTEMTIME {
            wYear: 2026,
            wMonth: 11,
            wDay: 8,
            wHour: 4,
            wMinute: 5,
            wSecond: 59,
            ..Default::default()
        };
        assert_eq!(tag_time(&t), "2026-11-08 04:05");
    }

    #[test]
    fn modes_name_their_files_as_the_profile_says() {
        let profile = profiles::RecordingProfile {
            mic_filename: "голос".into(),
            loopback_filename: "система".into(),
            mix_filename: "суміш".into(),
            ..Default::default()
        };
        let names = |mode| file_names(&mode, &profile);
        assert_eq!(names(OutputMode::Mix), ("суміш", None));
        assert_eq!(names(OutputMode::Microphone), ("голос", None));
        assert_eq!(names(OutputMode::Loopback), ("система", None));
        assert_eq!(
            names(OutputMode::MixPlusMicrophone),
            ("суміш", Some("голос"))
        );
        assert_eq!(
            names(OutputMode::MixPlusLoopback),
            ("суміш", Some("система"))
        );
        assert_eq!(names(OutputMode::SeparateFiles), ("голос", Some("система")));
    }

    #[test]
    fn log_time_keeps_the_plugin_layout() {
        // The same layout tauri-plugin-log writes, zero-padded, no milliseconds.
        let t = SYSTEMTIME {
            wYear: 2026,
            wMonth: 1,
            wDay: 5,
            wHour: 23,
            wMinute: 7,
            wSecond: 9,
            wMilliseconds: 987,
            ..Default::default()
        };
        assert_eq!(log_time(&t), "[2026-01-05][23:07:09]");
    }
}
