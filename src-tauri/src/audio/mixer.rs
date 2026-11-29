use crate::audio::types::{AudioCommand, OutputMode};
use crate::audio::writer::{OutputWriter, RecordedFile};
use crossbeam_channel::Receiver;
use ringbuf::traits::{Consumer, Observer};
use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler, WindowFunction};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub struct MixerConfig {
    pub mic_consumer: Option<ringbuf::HeapCons<f32>>,
    pub loopback_consumer: Option<ringbuf::HeapCons<f32>>,
    pub mic_sample_rate: u32,
    pub loopback_sample_rate: u32,
    pub mic_channels: u16,
    pub loopback_channels: u16,
    pub target_sample_rate: u32,
    pub target_channels: u16,
    pub output_mode: OutputMode,
    pub mic_volume: f32,
    pub loopback_volume: f32,
    pub writer: Box<dyn OutputWriter>,
    /// Secondary writer for parallel modes (MixPlusMicrophone, MixPlusLoopback, SeparateFiles).
    pub secondary_writer: Option<Box<dyn OutputWriter>>,
    pub command_rx: Receiver<AudioCommand>,
    /// Discard this many milliseconds of audio at startup to avoid capturing
    /// residual notification sound from the WASAPI render pipeline.
    pub warmup_discard_ms: u64,
}

pub struct MixerHandle {
    pub running: Arc<AtomicBool>,
    pub thread: Option<std::thread::JoinHandle<Vec<RecordedFile>>>,
}

impl MixerHandle {
    /// Stops the mixer and returns the files it wrote, the main one first.
    /// Empty when the mixer was already stopped.
    pub fn stop(&mut self) -> Vec<RecordedFile> {
        self.running.store(false, Ordering::Relaxed);
        match self.thread.take() {
            Some(handle) => handle.join().unwrap_or_default(),
            None => Vec::new(),
        }
    }
}

impl Drop for MixerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Start the mixer thread. Returns a handle to control it.
pub fn start_mixer(config: MixerConfig) -> anyhow::Result<MixerHandle> {
    let running = Arc::new(AtomicBool::new(true));
    let running_clone = running.clone();

    let thread = std::thread::Builder::new()
        .name("mixer".into())
        .spawn(move || mixer_loop(config, running_clone))?;

    Ok(MixerHandle {
        running,
        thread: Some(thread),
    })
}

/// Create a rubato resampler if source rate differs from target rate.
/// `chunk_frames` is the number of frames per channel (not total interleaved samples).
///
/// One FFT block per chunk and the BlackmanHarris2 window: the settings of
/// rubato 0.16's `FftFixedIn` with one sub-chunk, which set the filter and the
/// delay the recordings have always had. `Fft::new` would split larger chunks
/// (devices above 51.2 kHz) into several blocks and change both.
fn maybe_resampler(
    source_rate: u32,
    target_rate: u32,
    channels: usize,
    chunk_frames: usize,
) -> Option<Fft<f32>> {
    if source_rate == target_rate {
        return None;
    }
    Fft::new_custom(
        source_rate as usize,
        target_rate as usize,
        chunk_frames,
        1,
        channels,
        WindowFunction::BlackmanHarris2,
        FixedSync::Input,
    )
    .ok()
}

/// Convert mono samples to stereo by duplicating each sample.
fn mono_to_stereo(mono: &[f32]) -> Vec<f32> {
    let mut stereo = Vec::with_capacity(mono.len() * 2);
    for &s in mono {
        stereo.push(s);
        stereo.push(s);
    }
    stereo
}

/// Convert stereo samples to mono by averaging each pair.
fn stereo_to_mono(stereo: &[f32]) -> Vec<f32> {
    stereo.chunks(2).map(|c| (c[0] + c[1]) * 0.5).collect()
}

/// Resample exactly one chunk (`input_frames_next` frames) from the front of
/// `buf` (interleaved). Returns the resampled interleaved output: no frames
/// while the resampler is still filling its FFT block, then whole blocks.
fn resample_chunk(buf: &[f32], channels: usize, resampler: &mut Fft<f32>) -> Vec<f32> {
    let frames = buf.len() / channels;
    let resampled = InterleavedSlice::new(buf, channels, frames)
        .map_err(|e| e.to_string())
        .and_then(|input| resampler.process(&input, None).map_err(|e| e.to_string()));
    match resampled {
        Ok(output) => output.take_data(),
        Err(e) => {
            log::error!("Resample error: {}", e);
            buf.to_vec()
        }
    }
}

/// Convert audio between channel counts if needed.
fn convert_channels(samples: Vec<f32>, source_ch: usize, target_ch: usize) -> Vec<f32> {
    if source_ch == target_ch {
        samples
    } else if source_ch == 1 && target_ch == 2 {
        mono_to_stereo(&samples)
    } else if source_ch == 2 && target_ch == 1 {
        stereo_to_mono(&samples)
    } else {
        log::warn!("Unsupported channel conversion: {source_ch} → {target_ch}");
        samples
    }
}

fn mix_samples(
    mic: &[f32],
    loopback: &[f32],
    mic_vol: f32,
    loop_vol: f32,
    channels: usize,
) -> Vec<f32> {
    let mic_frames = mic.len() / channels;
    let loop_frames = loopback.len() / channels;
    let len_frames = mic_frames.max(loop_frames);
    let mut out = Vec::with_capacity(len_frames * channels);
    for frame in 0..len_frames {
        for ch in 0..channels {
            let idx = frame * channels + ch;
            let mic_s = mic.get(idx).copied().unwrap_or(0.0) * mic_vol;
            let loop_s = loopback.get(idx).copied().unwrap_or(0.0) * loop_vol;
            out.push((mic_s + loop_s).clamp(-1.0, 1.0));
        }
    }
    out
}

fn mixer_loop(mut config: MixerConfig, running: Arc<AtomicBool>) -> Vec<RecordedFile> {
    let mut paused = false;

    // After Resume, keep discarding until the loopback ring buffer has been quiet
    // for 20 ms (pipeline drained) or until a 500 ms safety deadline is reached.
    let mut pending_resume = false;
    let mut resume_quiet_since: Option<std::time::Instant> = None;
    let mut resume_deadline: Option<std::time::Instant> = None;

    // Discard the first warmup_discard_ms of audio at startup so that any
    // residual notification sound left in the WASAPI render pipeline is flushed
    // before we write to the WAV file.
    let warmup_end =
        std::time::Instant::now() + std::time::Duration::from_millis(config.warmup_discard_ms);

    let mut mic_volume = config.mic_volume;
    let mut loopback_volume = config.loopback_volume;
    let target_channels = config.target_channels as usize;
    let mic_channels = config.mic_channels as usize;
    let loopback_channels = config.loopback_channels as usize;

    // Read buffer — sized for ~10ms at max source sample rate
    let max_sr = config.mic_sample_rate.max(config.loopback_sample_rate);
    let chunk_frames = (max_sr as usize) / 100; // 10ms worth of frames

    // Fix #3: use actual channel counts for buffer sizing
    let mic_chunk_size = chunk_frames * mic_channels;
    let loopback_chunk_size = chunk_frames * loopback_channels;
    let mut mic_buf = vec![0.0f32; mic_chunk_size];
    let mut loopback_buf = vec![0.0f32; loopback_chunk_size];

    // Fix #1: pass chunk_frames (frames per channel) to maybe_resampler
    let mut mic_resampler = maybe_resampler(
        config.mic_sample_rate,
        config.target_sample_rate,
        mic_channels,
        chunk_frames,
    );
    let mut loopback_resampler = maybe_resampler(
        config.loopback_sample_rate,
        config.target_sample_rate,
        loopback_channels,
        chunk_frames,
    );

    // Fix #2: per-source staging buffers to accumulate samples before resampling
    let mut mic_staging: Vec<f32> = Vec::new();
    let mut loopback_staging: Vec<f32> = Vec::new();

    log::info!(
        "Mixer thread started, mode={:?}, target={}Hz/{}ch, mic={}Hz/{}ch, loop={}Hz/{}ch",
        config.output_mode,
        config.target_sample_rate,
        target_channels,
        config.mic_sample_rate,
        config.mic_channels,
        config.loopback_sample_rate,
        config.loopback_channels,
    );

    while running.load(Ordering::Relaxed) {
        // Check for commands (non-blocking)
        while let Ok(cmd) = config.command_rx.try_recv() {
            match cmd {
                AudioCommand::Pause => {
                    paused = true;
                    log::info!("Mixer paused");
                }
                AudioCommand::Resume => {
                    // Don't write immediately — wait for the loopback ring buffer
                    // to drain so residual notification-sound data is discarded.
                    pending_resume = true;
                    resume_quiet_since = None;
                    resume_deadline =
                        Some(std::time::Instant::now() + std::time::Duration::from_millis(500));
                    log::info!("Mixer: pending resume, waiting for pipeline drain");
                }
                AudioCommand::Stop => {
                    log::info!("Mixer received Stop");
                    running.store(false, Ordering::Relaxed);
                    break;
                }
                AudioCommand::SetMicVolume(v) => mic_volume = v,
                AudioCommand::SetLoopbackVolume(v) => loopback_volume = v,
            }
        }

        if !running.load(Ordering::Relaxed) {
            break;
        }

        // Read available samples from ring buffers into staging
        let mic_read = if let Some(ref mut consumer) = config.mic_consumer {
            let n = consumer.pop_slice(&mut mic_buf);
            if n > 0 {
                mic_staging.extend_from_slice(&mic_buf[..n]);
            }
            n
        } else {
            0
        };

        let loopback_read = if let Some(ref mut consumer) = config.loopback_consumer {
            let n = consumer.pop_slice(&mut loopback_buf);
            if n > 0 {
                loopback_staging.extend_from_slice(&loopback_buf[..n]);
            }
            n
        } else {
            0
        };

        // Advance pending-resume drain detection using the loopback read count.
        // We track how long the loopback ring buffer has been continuously empty;
        // once it stays empty for 20 ms we know the notification sound has been
        // fully captured and discarded, and it is safe to start writing.
        if pending_resume {
            let loopback_empty = config
                .loopback_consumer
                .as_ref()
                .map(|c| c.occupied_len() == 0 && loopback_read == 0)
                .unwrap_or(true); // no loopback source → consider it drained

            if loopback_empty {
                resume_quiet_since.get_or_insert_with(std::time::Instant::now);
            } else {
                resume_quiet_since = None;
            }

            let drained = resume_quiet_since
                .map(|t| t.elapsed().as_millis() >= 20)
                .unwrap_or(false);
            let timed_out = resume_deadline
                .map(|d| std::time::Instant::now() >= d)
                .unwrap_or(false);

            if drained || timed_out {
                pending_resume = false;
                paused = false;
                resume_quiet_since = None;
                resume_deadline = None;
                mic_staging.clear();
                loopback_staging.clear();
                log::info!(
                    "Mixer resumed ({})",
                    if drained {
                        "pipeline drained"
                    } else {
                        "timeout"
                    }
                );
            }
        }

        // If no data available from either source, sleep briefly to avoid busy-waiting
        if mic_read == 0 && loopback_read == 0 {
            std::thread::sleep(std::time::Duration::from_millis(1));
            continue;
        }

        let in_warmup = std::time::Instant::now() < warmup_end;
        if paused || in_warmup || pending_resume {
            // Drain staging buffers but don't write — prevents desync
            mic_staging.clear();
            loopback_staging.clear();
            continue;
        }

        // In Mix mode: only process when both sources have staged data.
        // Without this, single-source batches alternate and double the output duration.
        if matches!(
            config.output_mode,
            OutputMode::Mix
                | OutputMode::MixPlusMicrophone
                | OutputMode::MixPlusLoopback
                | OutputMode::SeparateFiles
        ) {
            let mic_min = if mic_resampler.is_some() {
                chunk_frames * mic_channels
            } else {
                mic_channels
            };
            let loop_min = if loopback_resampler.is_some() {
                chunk_frames * loopback_channels
            } else {
                loopback_channels
            };
            if mic_staging.len() < mic_min || loopback_staging.len() < loop_min {
                continue;
            }
        }

        // In Mix / SeparateFiles mode: drain equal frame counts from both sources to keep them in sync.
        // In single-source modes: drain all available (usize::MAX as sentinel).
        let (mic_drain_frames, loop_drain_frames) = if matches!(
            config.output_mode,
            OutputMode::Mix
                | OutputMode::MixPlusMicrophone
                | OutputMode::MixPlusLoopback
                | OutputMode::SeparateFiles
        ) {
            let mic_avail = mic_staging.len() / mic_channels;
            let loop_avail = loopback_staging.len() / loopback_channels;
            let min_avail = mic_avail.min(loop_avail);
            (
                if mic_resampler.is_some() {
                    (min_avail / chunk_frames) * chunk_frames
                } else {
                    min_avail
                },
                if loopback_resampler.is_some() {
                    (min_avail / chunk_frames) * chunk_frames
                } else {
                    min_avail
                },
            )
        } else {
            (usize::MAX, usize::MAX)
        };

        // Process mic — only resample when we have a full chunk; otherwise pass through directly
        let mic_processed = if let Some(ref mut resampler) = mic_resampler {
            let required = chunk_frames * mic_channels;
            let max_drain = mic_drain_frames.saturating_mul(mic_channels);
            let mut output = Vec::new();
            let mut drained = 0;
            while mic_staging.len() >= required && drained + required <= max_drain {
                let chunk: Vec<f32> = mic_staging.drain(..required).collect();
                let resampled = resample_chunk(&chunk, mic_channels, resampler);
                output.extend(resampled);
                drained += required;
            }
            convert_channels(output, mic_channels, target_channels)
        } else if !mic_staging.is_empty() {
            // No resampler — drain up to mic_drain_frames frames
            let frames = mic_drain_frames.min(mic_staging.len() / mic_channels);
            let available: Vec<f32> = mic_staging.drain(..frames * mic_channels).collect();
            convert_channels(available, mic_channels, target_channels)
        } else {
            vec![]
        };

        // Process loopback — same pattern
        let loop_processed = if let Some(ref mut resampler) = loopback_resampler {
            let required = chunk_frames * loopback_channels;
            let max_drain = loop_drain_frames.saturating_mul(loopback_channels);
            let mut output = Vec::new();
            let mut drained = 0;
            while loopback_staging.len() >= required && drained + required <= max_drain {
                let chunk: Vec<f32> = loopback_staging.drain(..required).collect();
                let resampled = resample_chunk(&chunk, loopback_channels, resampler);
                output.extend(resampled);
                drained += required;
            }
            convert_channels(output, loopback_channels, target_channels)
        } else if !loopback_staging.is_empty() {
            // No resampler — drain up to loop_drain_frames frames
            let frames = loop_drain_frames.min(loopback_staging.len() / loopback_channels);
            let available: Vec<f32> = loopback_staging
                .drain(..frames * loopback_channels)
                .collect();
            convert_channels(available, loopback_channels, target_channels)
        } else {
            vec![]
        };

        // Apply volume, mix, clip, and write based on mode
        let output = match config.output_mode {
            OutputMode::Microphone => mic_processed
                .iter()
                .map(|&s| (s * mic_volume).clamp(-1.0, 1.0))
                .collect::<Vec<_>>(),
            OutputMode::Loopback => loop_processed
                .iter()
                .map(|&s| (s * loopback_volume).clamp(-1.0, 1.0))
                .collect::<Vec<_>>(),
            OutputMode::Mix => mix_samples(
                &mic_processed,
                &loop_processed,
                mic_volume,
                loopback_volume,
                target_channels,
            ),
            OutputMode::MixPlusMicrophone => {
                let mix = mix_samples(
                    &mic_processed,
                    &loop_processed,
                    mic_volume,
                    loopback_volume,
                    target_channels,
                );
                let mic_only: Vec<f32> = mic_processed
                    .iter()
                    .map(|&s| (s * mic_volume).clamp(-1.0, 1.0))
                    .collect();
                if !mic_only.is_empty() {
                    if let Some(ref mut sw) = config.secondary_writer {
                        if let Err(e) = sw.write_samples(&mic_only) {
                            log::error!("Secondary WAV write error: {}", e);
                        }
                    }
                }
                mix
            }
            OutputMode::MixPlusLoopback => {
                let mix = mix_samples(
                    &mic_processed,
                    &loop_processed,
                    mic_volume,
                    loopback_volume,
                    target_channels,
                );
                let loop_only: Vec<f32> = loop_processed
                    .iter()
                    .map(|&s| (s * loopback_volume).clamp(-1.0, 1.0))
                    .collect();
                if !loop_only.is_empty() {
                    if let Some(ref mut sw) = config.secondary_writer {
                        if let Err(e) = sw.write_samples(&loop_only) {
                            log::error!("Secondary WAV write error: {}", e);
                        }
                    }
                }
                mix
            }
            OutputMode::SeparateFiles => {
                // Write loopback to secondary writer
                let loop_only: Vec<f32> = loop_processed
                    .iter()
                    .map(|&s| (s * loopback_volume).clamp(-1.0, 1.0))
                    .collect();
                if !loop_only.is_empty() {
                    if let Some(ref mut sw) = config.secondary_writer {
                        if let Err(e) = sw.write_samples(&loop_only) {
                            log::error!("Secondary WAV write error: {}", e);
                        }
                    }
                }
                // Return mic samples for primary writer
                mic_processed
                    .iter()
                    .map(|&s| (s * mic_volume).clamp(-1.0, 1.0))
                    .collect()
            }
        };

        if !output.is_empty() {
            if let Err(e) = config.writer.write_samples(&output) {
                log::error!("WAV write error: {}", e);
                break;
            }
        }
    }

    // Finalize the WAV file, then the secondary one (parallel modes)
    let mut files = vec![config.writer.finalize()];
    if let Some(sw) = config.secondary_writer {
        files.push(sw.finalize());
    }
    for file in &files {
        log::info!(
            "Recording saved: {} ({} frames)",
            file.path.display(),
            file.frames
        );
    }

    log::info!("Mixer thread stopped");
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mono_to_stereo_duplicates_samples() {
        let mono = vec![0.5, -0.3, 1.0];
        let stereo = mono_to_stereo(&mono);
        assert_eq!(stereo, vec![0.5, 0.5, -0.3, -0.3, 1.0, 1.0]);
    }

    #[test]
    fn mono_to_stereo_empty() {
        assert_eq!(mono_to_stereo(&[]), Vec::<f32>::new());
    }

    #[test]
    fn stereo_to_mono_averages_pairs() {
        let stereo = vec![0.6, 0.4, -0.2, -0.8];
        let mono = stereo_to_mono(&stereo);
        assert_eq!(mono.len(), 2);
        assert!((mono[0] - 0.5).abs() < 0.001);
        assert!((mono[1] + 0.5).abs() < 0.001);
    }

    #[test]
    fn stereo_to_mono_empty() {
        assert_eq!(stereo_to_mono(&[]), Vec::<f32>::new());
    }

    #[test]
    fn convert_channels_same_passthrough() {
        let data = vec![1.0, 2.0, 3.0, 4.0];
        let result = convert_channels(data.clone(), 2, 2);
        assert_eq!(result, data);
    }

    #[test]
    fn convert_channels_mono_to_stereo() {
        let mono = vec![0.5, -0.3];
        let stereo = convert_channels(mono, 1, 2);
        assert_eq!(stereo, vec![0.5, 0.5, -0.3, -0.3]);
    }

    #[test]
    fn convert_channels_stereo_to_mono() {
        let stereo = vec![0.6, 0.4, -0.2, -0.8];
        let mono = convert_channels(stereo, 2, 1);
        assert_eq!(mono.len(), 2);
        assert!((mono[0] - 0.5).abs() < 0.001);
        assert!((mono[1] + 0.5).abs() < 0.001);
    }

    #[test]
    fn convert_channels_unsupported_passthrough() {
        let data = vec![1.0, 2.0, 3.0];
        let result = convert_channels(data.clone(), 3, 5);
        assert_eq!(result, data);
    }

    #[test]
    fn mix_samples_combines_with_volume() {
        let mic = vec![0.5, 0.5];
        let loopback = vec![0.3, 0.3];
        let result = mix_samples(&mic, &loopback, 1.0, 1.0, 2);
        assert_eq!(result.len(), 2);
        assert!((result[0] - 0.8).abs() < 0.001);
        assert!((result[1] - 0.8).abs() < 0.001);
    }

    #[test]
    fn mix_samples_clamps_output() {
        let mic = vec![0.9];
        let loopback = vec![0.9];
        let result = mix_samples(&mic, &loopback, 1.0, 1.0, 1);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0], 1.0); // clamped
    }

    #[test]
    fn stopped_mixer_returns_each_file_with_the_frames_it_wrote() {
        use crate::audio::writer::WavOutputWriter;
        use ringbuf::traits::{Producer, Split};

        let dir =
            std::env::temp_dir().join(format!("audiocaptor-mixer-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // A tenth of a second from each source, already at the target rate.
        let frames = 4800usize;
        let (mut mic_tx, mic_rx) = ringbuf::HeapRb::<f32>::new(frames * 2).split();
        let (mut loop_tx, loop_rx) = ringbuf::HeapRb::<f32>::new(frames * 2).split();
        assert_eq!(mic_tx.push_slice(&vec![0.25; frames * 2]), frames * 2);
        assert_eq!(loop_tx.push_slice(&vec![0.5; frames * 2]), frames * 2);
        let (command_tx, command_rx) = crossbeam_channel::bounded(4);
        let mut handle = start_mixer(MixerConfig {
            mic_consumer: Some(mic_rx),
            loopback_consumer: Some(loop_rx),
            mic_sample_rate: 48000,
            loopback_sample_rate: 48000,
            mic_channels: 2,
            loopback_channels: 2,
            target_sample_rate: 48000,
            target_channels: 2,
            output_mode: OutputMode::MixPlusMicrophone,
            mic_volume: 1.0,
            loopback_volume: 1.0,
            writer: Box::new(WavOutputWriter::new(dir.join("mix.wav"), 48000, 2).unwrap()),
            secondary_writer: Some(Box::new(
                WavOutputWriter::new(dir.join("mic.wav"), 48000, 2).unwrap(),
            )),
            command_rx,
            warmup_discard_ms: 0,
        })
        .unwrap();

        // Once the mixer has taken everything, stop it as the app does. The
        // mixer writes what it took before it looks at the command.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !(mic_tx.is_empty() && loop_tx.is_empty()) {
            assert!(std::time::Instant::now() < deadline, "the mixer reads");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        command_tx.send(AudioCommand::Stop).unwrap();
        let files = handle.stop();

        // Both files of the mode, the main one first, each with the number of
        // frames that are really in it.
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].path, dir.join("mix.wav"));
        assert_eq!(files[1].path, dir.join("mic.wav"));
        for file in &files {
            assert_eq!(file.frames, frames as u64, "{}", file.path.display());
            assert_eq!((file.sample_rate, file.channels), (48000, 2));
            let wav = hound::WavReader::open(&file.path).unwrap();
            assert_eq!(u64::from(wav.duration()), file.frames);
        }
        assert!(
            handle.stop().is_empty(),
            "nothing more after the first stop"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Feeds `seconds` of a `hz` tone at `device` Hz through the mixer's
    /// resampler for `profile` Hz in chunks of `chunk` frames, as the mixer
    /// loop does, and returns the resampler and its interleaved output.
    fn resample_tone(
        device: u32,
        profile: u32,
        channels: usize,
        chunk: usize,
        seconds: f32,
        hz: f32,
    ) -> (Fft<f32>, Vec<f32>, usize) {
        let mut resampler = maybe_resampler(device, profile, channels, chunk).unwrap();
        let chunks = (seconds * device as f32) as usize / chunk;
        let mut output = Vec::new();
        for k in 0..chunks {
            let buf: Vec<f32> = (k * chunk..(k + 1) * chunk)
                .flat_map(|frame| {
                    let t = frame as f32 / device as f32;
                    let s = 0.5 * (2.0 * std::f32::consts::PI * hz * t).sin();
                    std::iter::repeat_n(s, channels)
                })
                .collect();
            output.extend(resample_chunk(&buf, channels, &mut resampler));
        }
        (resampler, output, chunks * chunk)
    }

    /// The pitch of a mono tone from its rising zero crossings.
    fn tone_hz(samples: &[f32], rate: u32) -> f32 {
        let rising = samples
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count();
        rising as f32 * rate as f32 / samples.len() as f32
    }

    #[test]
    fn same_rate_needs_no_resampler() {
        assert!(maybe_resampler(48_000, 48_000, 2, 480).is_none());
    }

    #[test]
    fn resampling_keeps_duration_pitch_and_level_at_every_profile_rate() {
        // (device rate, profile rate, chunk): the chunk is 10 ms of the faster
        // of the two devices, so a 44.1 kHz device beside a 48 kHz one gets
        // 480-frame chunks that are not whole FFT blocks.
        let cases = [
            (48_000, 8_000, 480),
            (48_000, 16_000, 480),
            (48_000, 44_100, 480),
            (44_100, 8_000, 441),
            (44_100, 16_000, 441),
            (44_100, 48_000, 441),
            (44_100, 48_000, 480),
            (16_000, 48_000, 480),
            (96_000, 48_000, 960),
            (96_000, 8_000, 960),
        ];
        for (device, profile, chunk) in cases {
            for channels in [1usize, 2] {
                let what = format!("{device} -> {profile} Hz, chunk {chunk}, {channels} ch");
                let (resampler, output, frames_in) =
                    resample_tone(device, profile, channels, chunk, 2.0, 1000.0);
                assert_eq!(output.len() % channels, 0, "{what}");
                let frames_out = output.len() / channels;

                // Duration: the input's length at the profile rate, short by
                // at most the part of one FFT block still in the resampler.
                let expected = frames_in as f64 * profile as f64 / device as f64;
                let block_out = 2 * resampler.output_delay();
                assert!(
                    frames_out as f64 <= expected + 0.5
                        && frames_out as f64 > expected - block_out as f64,
                    "{what}: {frames_out} frames, expected about {expected}"
                );

                // Every channel carries the same tone.
                let ch: Vec<Vec<f32>> = (0..channels)
                    .map(|c| output.iter().skip(c).step_by(channels).copied().collect())
                    .collect();
                for c in &ch[1..] {
                    assert_eq!(c, &ch[0], "{what}");
                }

                // Pitch and level, after the resampler's delay has passed.
                let steady = &ch[0][resampler.output_delay() + profile as usize / 10..];
                let hz = tone_hz(steady, profile);
                assert!((hz - 1000.0).abs() < 5.0, "{what}: {hz} Hz");
                let rms = (steady.iter().map(|s| s * s).sum::<f32>() / steady.len() as f32).sqrt();
                let expected_rms = 0.5 / 2f32.sqrt();
                assert!(
                    (rms / expected_rms - 1.0).abs() < 0.01,
                    "{what}: RMS {rms}, expected {expected_rms}"
                );
            }
        }
    }

    #[test]
    fn resampler_uses_one_fft_block_per_chunk() {
        // rubato 0.16's `FftFixedIn` with one sub-chunk: the FFT block is the
        // chunk rounded up to whole blocks of the rate ratio, and the delay is
        // half the output block. `Fft::new` would split a 960-frame chunk into
        // three blocks and give a 80-frame delay here.
        for (device, profile, chunk, delay) in [
            (96_000, 48_000, 960, 240),
            (48_000, 44_100, 480, 220),
            (44_100, 48_000, 441, 240),
            (44_100, 48_000, 480, 320),
            (48_000, 8_000, 480, 40),
        ] {
            let resampler = maybe_resampler(device, profile, 2, chunk).unwrap();
            assert_eq!(
                resampler.output_delay(),
                delay,
                "{device} -> {profile} Hz, chunk {chunk}"
            );
            assert_eq!(resampler.input_frames_next(), chunk);
        }
    }

    #[test]
    fn mix_samples_handles_unequal_lengths() {
        let mic = vec![0.5, 0.5, 0.5, 0.5]; // 2 frames stereo
        let loopback = vec![0.3, 0.3]; // 1 frame stereo
        let result = mix_samples(&mic, &loopback, 1.0, 1.0, 2);
        assert_eq!(result.len(), 4); // max frames * channels
    }
}
