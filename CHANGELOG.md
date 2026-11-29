# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.5.0] — 2026-11-29

### Added

- An "Open recordings folder (Alt+O)" button in the main window, next to Minimize to tray. The button and Alt+O open the recordings folder of the active profile in Explorer, as the tray menu does, also while recording; the folder is created if it is not there yet. In the Tab order the button comes right after Minimize to tray.
- Opus, MP3 and FLAC recordings now have tags: the title is the date and time the recording started (for example `2026-11-28 14:05`), the album is the name of the profile, and the artist is AudioCaptor. Players, phones, Explorer and screen readers show them instead of the file name. When a recording writes two files, the title starts with the file's name from the profile, as the file name does, for example `mic 2026-11-28 14:05`. WAV recordings get no tags. Recordings that waited in the conversion queue of an older version get only the artist.
- New keys in the main window: Ctrl+N creates a profile, F2 on the profile list edits the active profile, Delete on the profile list deletes it (with one profile left, the screen reader says that the last profile cannot be deleted), and Ctrl+Comma opens the settings. These four do nothing while recording, and they and Alt+O do nothing while a dialog is open. They work under any keyboard layout.
- Every item of the tray menu has an underlined letter: open the menu and press the letter to run the item, and the screen reader reads the letter with the item. In English they are the letters of the window's keys (S Start, P Pause, R Resume, T Stop, O Open Recordings Folder), and W, A and Q for Show / Hide Window, About and Quit.
- The About dialog and the README now list all keys of the window, F1 and Alt+F4 included, and Enter and Escape in dialogs. They also say how to copy the path of a recording (Alt+O, then Alt+D and Ctrl+C in Explorer, or Ctrl+Shift+C on a file).

### Changed

- In Settings, the theme is now chosen from a "Theme" list with Auto (Windows), Light and Dark, like the Language list, instead of three separate buttons. The list is one Tab stop, the screen reader reads its name, the chosen theme and the hint once, and the arrow keys change the theme at once. The choice is saved as before.
- The Output Folder field of a profile now shows the full path of the folder, for example the `Recordings` folder inside `AudioCaptor-data`, instead of only `Recordings`. You can reach it with Tab and copy it with Ctrl+A and Ctrl+C. The profile keeps the folder as before, so the default folder stays next to the program when you move it.
- The profile AudioCaptor creates on its first run, or when it could not read its settings, is now called "My recordings" in English and "Мої записи" in Ukrainian, in the language of that first run, instead of "Default". This name is also the album of its Opus, MP3 and FLAC recordings. Profiles you already have, "Default" included, keep their names, and a later change of the interface language does not rename the profile. You can rename it yourself with F2 on the profile list.

### Fixed

- Alt+S, Alt+P, Alt+R, Alt+T and Alt+I now work under any keyboard layout. They take the key you press, not the letter it types. Before, under the Ukrainian layout they did nothing: the recording did not start, pause, resume or stop, and Alt+I said nothing.
- The Pause button no longer blends with the red Stop button next to it. It is now yellow with black text, in the light and the dark theme, so the two differ in brightness, also for people who find red and green hard to tell apart.

## [0.4.2] — 2026-11-28

### Fixed

- A WAV recording cut short because AudioCaptor crashed or was ended in Task Manager now opens with its real length and misses at most about the last second. Before, the sound was in the file, but the file said it was empty, so some players showed a length of zero or did not open it. In a profile with Opus, MP3 or FLAC, such a recording stays a WAV file, as before.
- A WAV recording longer than about 6 h 12 min at 48 kHz (6 h 45 min at 44.1 kHz) now plays to its end. Past 4 GB, the most a WAV file can hold, AudioCaptor goes on writing the same file as RF64, the form of WAV for larger files, and the file keeps its `.wav` name. Before, the length in the file went wrong past 4 GB, and players played only part of the recording or nothing. Not every program opens RF64: see "WAV recordings over 4 GB" in the README. A shorter recording is an ordinary WAV, as before. In a profile with Opus, MP3 or FLAC the converted file already held the whole recording.
- A key that cannot be the global hotkey no longer leaves the Settings dialog stuck. After Capture, such a key (for example the Applications key) now makes the screen reader say once that it could not be set, with the key's name and the reason: it cannot be a global hotkey, or another program already uses it. The capture ends, focus stays on the Capture button so you can try another key at once, and your previous hotkey keeps working and stays saved (or there is still none). Before, the dialog kept waiting for a key and said nothing, the previous hotkey stopped working, and the key that did not work could be saved in its place. Keys without Ctrl or Alt are still accepted, as before.
- The global hotkey can now be set under any keyboard layout. Capture takes the key you press, not the character it types, and names it in Latin letters and digits, the way shortcuts are named: Ctrl with the Й/Q key is "Ctrl+Q" under the Ukrainian layout too, and Ctrl+Shift+1 is "Ctrl+Shift+1". The hotkey field and the screen reader use that name. Before, under the Ukrainian layout Ctrl with a letter came out as a Cyrillic letter (Ctrl+Й), and Shift with a digit as a symbol (Ctrl+Shift+!) under any layout, and such a key could not be set. Punctuation keys are named by word, such as "Ctrl+Period" or "Ctrl+Minus". A hotkey you already saved, such as Pause or Ctrl+Alt+R, keeps working and shows as before.
- Tab now goes round the main window without extra words from the screen reader. Tab on the last control (Start recording, or Stop recording while recording) moves straight to the first one, Minimize to tray, and Shift+Tab on Minimize to tray moves straight to the last control. Before, focus left the window's content for a moment there, and the screen reader sometimes said "blank" and "application" before it named the button. The rest of the Tab order and the dialogs are unchanged.

### Changed

- If you go back to AudioCaptor 0.4.1, a recording over 4 GB that is still waiting for its conversion to Opus, MP3 or FLAC stays a WAV file there, because 0.4.1 cannot convert RF64. Let the conversion finish before you go back.

## [0.4.1] — 2026-11-28

### Fixed

- After a recording stops in an Opus, MP3 or FLAC profile, the screen reader now always says first that the recording stopped and then how its conversion ended, even when the conversion ends at once. Before, when the conversion failed at once (for example, on the N editions of Windows without the Media Feature Pack) or a very short recording was converted at once, the screen reader skipped "Recording stopped" and read only the end of the conversion. To leave time for the stop announcement, the end of a conversion and the message about a recording that could not be converted now come no sooner than three seconds after the stop.
- Alt+S now says why a recording does not start when the profile needs a device that is not selected, for example "Select a system audio device": the same hint as the disabled Start recording button. Before, Alt+S did nothing and the screen reader said nothing. Focus stays where it was. The global recording hotkey in this state plays the warning sound and does not start a recording, as before.
- The keys and the menu of the built-in browser no longer work in the AudioCaptor window. Before, F5 or Ctrl+R reloaded the window: it went back to its starting state, an unsaved profile was lost, and during a recording the screen reader wrongly said "Recording started". Ctrl+P opened printing, Ctrl+F, F3 and Ctrl+G opened a search bar, and the Applications key, Shift+F10 or a right click opened a browser menu with items such as "Reload" and "Print". Copy, paste, cut, select all and undo still work in the text fields.
- The time in the app's log (`AudioCaptor-data/logs/audiocaptor.log`) now matches the Windows clock. Before, every line was stamped in UTC: on a PC two hours ahead of UTC, a recording started at 23:17 was logged at 21:17, and near midnight even the date was a day off. The rest of the line is unchanged.
- An unreadable `settings.json` that AudioCaptor could not copy at startup (for example, because another program briefly locked it or the disk was full) is no longer overwritten by the first change of a setting. Before your first change is saved, AudioCaptor tries again to copy the file to `settings.unreadable.json`, and saves your settings as usual once the copy is made. If the copy fails again, `settings.json` stays as it is until AudioCaptor restarts: your changes work until you close the app, but are not saved.
- The screen reader now reads the hints and actions of the Settings dialog. On the Language list it reads "Change takes effect after restart" as the list's description, and says it again once you pick another language (not when you go back to the language AudioCaptor runs in). Entering the Theme buttons, it reads "Auto follows the Windows color setting". After Capture it says "Press a key. Escape to cancel", and focus stays on the Capture button; before, the button was disabled while it had focus, and the screen reader said nothing. Escape then says "Hotkey capture cancelled" and moves focus to the hotkey field, and Clear says "Hotkey cleared". The hotkey field is read as "Global Hotkey: Pause", or "Global Hotkey: not set" without a hotkey; before, it was "Current hotkey: Pause", or just "Not set".

## [0.4.0] — 2026-11-27

### Added

- Recordings can now be saved as FLAC, a lossless format: the file holds exactly the sound of the WAV, sample for sample, and takes less space. The Format list of a profile has a new entry, "FLAC (lossless)". How much smaller the file gets depends on the sound: an hour of quiet speech at 48 kHz takes about 130 MB instead of 691 MB, an hour of music about 380 MB. As with Opus and MP3, the recording is written as WAV and converted in the background when you stop it (an hour takes about a quarter of a minute on a recent PC). The WAV is deleted only after AudioCaptor has decoded the whole `.flac` file and found every sample the same as in the WAV.
- FLAC works at every sample rate of a profile and keeps the sample rate and the channels of the recording as they are. It needs no encoder from Windows, so it also works on the N and KN editions without the Media Feature Pack.

### Changed

- If you go back to AudioCaptor 0.3.0, a profile with the FLAC format records WAV there. The format works again after you update, unless you saved that profile in 0.3.0.

### Fixed

- The profile dialog now closes with the first press of Escape. Before, after a profile had been saved with Enter, the built-in browser of AudioCaptor offered the saved name as an autofill suggestion in the empty Name field: the screen reader announced the suggestions, and the first Escape only hid them. The text fields of the profile dialog no longer show autofill suggestions.

## [0.3.0] — 2026-11-27

### Added

- Recordings can now be saved as MP3, the format that every player, phone and website opens. The Format list of a profile has three new entries: "MP3 — speech (mono, 64 kbps)", about 29 MB per hour; "MP3 — standard (128 kbps)", about 58 MB per hour; and "MP3 — high quality (320 kbps)", about 144 MB per hour, for music. As with Opus, the recording is written as WAV and converted in the background when you stop it (an hour takes about a quarter of a minute on a recent PC), and the WAV is deleted only after AudioCaptor has checked that the `.mp3` file is whole and lasts as long as the recording.
- MP3 files are made by the MP3 encoder that comes with Windows, so AudioCaptor stays a single small file. The N and KN editions of Windows have no such encoder until the Media Feature Pack is installed: there a recording in an MP3 profile stays WAV, the warning sound plays and a message, which the screen reader reads, says how to install the Media Feature Pack. AudioCaptor itself starts and works as before on these editions.
- MP3 works at every sample rate of a profile. At 16 and 8 kHz MP3 allows only lower bitrates, so "standard" and "high quality" give 80 kbit/s at 16 kHz and 32 kbit/s at 8 kHz, and "speech" 48 and 16 kbit/s.

### Changed

- Conversions to Opus and MP3 now run at a lower priority, so a recording that you make while an earlier one is being converted always comes first.
- If you go back to AudioCaptor 0.2.0, a profile with an MP3 format records WAV there. The format works again after you update, unless you saved that profile in 0.2.0.

## [0.2.0] — 2026-11-26

### Added

- Recordings can now be saved as Opus, a compressed format that takes many times less space than WAV. Edit a profile and choose its new Format: "WAV (uncompressed)", which stays the default, "Opus — speech (mono)", about 14 MB per hour, or "Opus — music (stereo)", about 43 MB per hour; an hour of WAV at 48 kHz takes 691 MB. The recording is still written as WAV. When you stop it, AudioCaptor converts it in the background (an hour takes about half a minute on a recent PC), checks that the new `.opus` file can be decoded and lasts exactly as long as the recording, and only then deletes the WAV. Recordings are converted one at a time, in the order you stopped them, and you can start a new recording meanwhile.
- If a recording cannot be converted, it is not lost: the WAV stays, no unfinished `.opus` file is left, the warning sound plays (unless another recording is running, so that the sound does not get into it) and a message, which the screen reader reads, says where the WAV is.
- The screen reader says when a conversion starts and when all conversions are finished. `Alt+I` now also says that a conversion is running, about how long is left for all of them and how many files are waiting.
- If you exit while recordings are being converted or are waiting for it, AudioCaptor asks first. Nothing is lost if you exit: the WAV stays whole, no unfinished `.opus` file is left, and the conversion is finished the next time AudioCaptor starts, which the screen reader says. The setting that turns this question off is the one for recordings, now called "Confirm exit during recording or conversion".
- Opus works at every sample rate of a profile. A 44.1 kHz recording is converted to 48 kHz, because Opus has no 44.1 kHz. At 16 and 8 kHz the sample rate itself limits the quality, so the files are smaller there (speech 24 and 16 kbit/s, music 48 and 32 kbit/s instead of 32 and 96): a higher bitrate would not sound better.

### Changed

- When you update, the first start of AudioCaptor 0.2.0 moves `settings.json` to a new version (from 5 to 6). Your profiles and settings stay as they were, and every profile gets the Format "WAV (uncompressed)", so recording works as before until you choose Opus.
- If you go back to AudioCaptor 0.1.x, it opens the new `settings.json` with your profiles and settings in place, but it does not know the Format and records WAV. Once it saves its settings (for example, after you change a setting or a profile), the profiles lose their Format; after you update again, choose the format once more.

### Fixed

- Pressing `Alt+I` again in the same state now announces the status again. Before, the screen reader stayed silent the second time: "Ready" twice in a row, or the conversion status pressed twice within a few seconds.

## [0.1.2] — 2026-11-26

### Fixed

- NVDA now reads the title of the About dialog once instead of three times when it opens, and Enter closes About, as Escape and Close already did.
- If AudioCaptor cannot read `settings.json` (for example, it is damaged or empty), it no longer erases your settings without a word: it keeps the old file next to the new one as `settings.unreadable.json` (never overwriting an earlier copy), plays the warning sound and shows a message, which the screen reader reads, saying that the settings were reset to defaults and where the old file is. Settings are also saved through a temporary file now, so a power cut while saving cannot leave a damaged `settings.json`.

### Changed

- AudioCaptor now keeps the data of its built-in browser (Microsoft Edge WebView2, which draws the window) in a new `AudioCaptor-webview` folder next to `AudioCaptor.exe` instead of `%LOCALAPPDATA%\com.audiocaptor.app\EBWebView`, so copies in different folders no longer share it. The folder holds only the browser's cache and its own state, none of your settings or recordings; if you delete it while AudioCaptor is closed, the app creates it again. With Scoop it lies in the folder of each version, so after an update the browser starts with an empty cache. This version neither uses nor deletes the old `EBWebView` folder, so an older copy still works; you can delete it once you no longer need AudioCaptor 0.1.1 or older.

## [0.1.1] — 2026-11-25

### Fixed

- Starting AudioCaptor again while it is already running now brings its window to the front, even when it is hidden in the tray or minimized to the taskbar; before, nothing happened and the screen reader said nothing. Recording and pause are not affected.
- When you close a dialog (About, Settings, a profile, or the delete or exit confirmation), keyboard focus now goes back to where it was when the dialog opened, for example the button that opened it, and the screen reader reads it. After you save or delete a profile, focus goes to the profile list instead, and the screen reader names the active profile. Before, focus always jumped to the About button or the profile list, and after Cancel in the exit confirmation during a recording it was lost. When the place to go back to is no longer available, focus goes to the profile list, or to the recording buttons while recording.
- Keyboard focus is no longer lost when recording starts, pauses, resumes or stops. When the control with focus becomes unavailable during recording (the profile list and its buttons, the device lists) or a recording button goes away, focus moves to the recording button of the new state (Start, Pause or Resume), and the screen reader names it. Before, the screen reader said "unavailable" or only the app name, and you had to find your place again. Focus on Stop now stays there when you pause or resume.
- When you resume a paused recording, the screen reader now says "Recording resumed" instead of "Recording started", so you can tell it apart from a new recording. The announcement is the same however you resume: Alt+R, the Resume button, the global hotkey or the tray menu.
- When AudioCaptor starts, the screen reader now says its name once before it names the profile list. Before, NVDA said "AudioCaptor" six or seven times in a row.
- AudioCaptor now keeps its log only in the `AudioCaptor-data\logs` folder next to the exe, and the log no longer fills up with technical lines from the audio library. Before, it also wrote a second log to `%LOCALAPPDATA%\com.audiocaptor.app\logs`. You can delete that `logs` folder: earlier versions left it behind.
- About, opened with F1 or from the tray menu while Settings or the delete or exit confirmation is open, now appears on top of that dialog. Before, it opened behind it: the keys went to About and the screen reader read About, but the screen showed the other dialog. Any dialog that opens over another one now appears on top of it.

## [0.1.0] — 2026-04-20

Initial release.

### Added

- System audio capture (WASAPI loopback) and microphone recording
- Real-time mixer with per-source volume control and resampling
- Multiple output modes: Microphone, System, Mix, Mix + Mic, Mix + Loopback, Separate Files
- WAV output at 8, 16, 44.1, or 48 kHz sample rates
- Recording profiles with per-profile output folder, mode, sample rate, volume, and filename patterns
- Global hotkey (`Pause/Break`) with short press (start/pause/resume) and long press (stop)
- System tray with Show/Hide, recording controls, and Open Recordings Folder
- Sound notifications for start, pause, and stop events
- Hot-plug device detection (IMMNotificationClient)
- Auto, Light, and Dark themes
- Internationalization: English and Ukrainian
- Portable mode — single `.exe`, all data in `AudioCaptor-data/` folder
- Full accessibility: ARIA labels, keyboard navigation, screen reader support, `Alt+I` status announcement
- About dialog with hotkeys reference and quick start guide
- Settings migration (v1 → v2 → v3 → v4 → v5)
- Scoop package manifest in [ruslan-rv-ua/scoop-bucket](https://github.com/ruslan-rv-ua/scoop-bucket)

[0.5.0]: https://github.com/ruslan-rv-ua/AudioCaptor/releases/tag/v0.5.0
[0.4.2]: https://github.com/ruslan-rv-ua/AudioCaptor/releases/tag/v0.4.2
[0.4.1]: https://github.com/ruslan-rv-ua/AudioCaptor/releases/tag/v0.4.1
[0.4.0]: https://github.com/ruslan-rv-ua/AudioCaptor/releases/tag/v0.4.0
[0.3.0]: https://github.com/ruslan-rv-ua/AudioCaptor/releases/tag/v0.3.0
[0.2.0]: https://github.com/ruslan-rv-ua/AudioCaptor/releases/tag/v0.2.0
[0.1.2]: https://github.com/ruslan-rv-ua/AudioCaptor/releases/tag/v0.1.2
[0.1.1]: https://github.com/ruslan-rv-ua/AudioCaptor/releases/tag/v0.1.1
[0.1.0]: https://github.com/ruslan-rv-ua/AudioCaptor/releases/tag/v0.1.0
