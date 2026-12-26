//! Owlroom's own sound for its notifications: an owl that calls three times.
//! With a sound of the system nobody could tell who called.
//!
//! `assets/sounds/make.mjs` makes the file. It is part of the program and not
//! compressed, so Windows plays it straight from memory: no decoder, no file
//! and no thread of ours.

use std::sync::Mutex;
use std::time::{Duration, Instant};

static WAV: &[u8] = include_bytes!("../assets/sounds/owlroom.wav");

/// A little less than the file: its end is silent.
const LENGTH: Duration = Duration::from_millis(800);

static LAST: Mutex<Option<Instant>> = Mutex::new(None);

/// Play it once, `volume` from 0 to 1. Several sessions that call at the same
/// moment are heard as one call, and start one player.
pub fn play(volume: f64) {
    if !volume.is_finite() || volume <= 0.0 {
        return;
    }
    let mut last = LAST.lock().unwrap_or_else(|broken| broken.into_inner());
    if starts(&mut last, Instant::now()) {
        drop(last);
        play_now(volume.min(1.0));
    }
}

fn starts(last: &mut Option<Instant>, now: Instant) -> bool {
    let plays = last.is_some_and(|last| now.duration_since(last) < LENGTH);
    if !plays {
        *last = Some(now);
    }
    !plays
}

#[cfg(windows)]
fn play_now(volume: f64) {
    if !crate::audio::play_wav_in_memory_async(at_volume(volume)) {
        tracing::warn!(target: "owlroom::audio", "Windows did not play the notification sound");
    }
}

/// The file at a volume. Windows only plays a file as loud as it is, and reads
/// it while it plays, so the quieter ones are kept: one for each step that
/// somebody uses, 38 KB each.
#[cfg(any(windows, test))]
fn at_volume(volume: f64) -> &'static [u8] {
    use std::sync::OnceLock;
    const STEPS: usize = 20;
    static QUIETER: [OnceLock<Vec<u8>>; STEPS] = [const { OnceLock::new() }; STEPS];
    let step = (volume * STEPS as f64).round().max(1.0) as usize;
    let Some(kept) = QUIETER.get(step) else {
        return WAV;
    };
    kept.get_or_init(|| {
        let (head, samples) = WAV.split_at(HEAD);
        let quieter = samples.as_chunks::<2>().0.iter().flat_map(|sample| {
            let sample = f64::from(i16::from_le_bytes(*sample));
            ((sample * step as f64 / STEPS as f64).round() as i16).to_le_bytes()
        });
        head.iter().copied().chain(quieter).collect()
    })
}

/// What stands before the samples.
#[cfg(any(windows, test))]
const HEAD: usize = 44;

/// The players of macOS and Linux read files.
#[cfg(not(windows))]
fn play_now(volume: f64) {
    match file_in(&crate::path::data_dir()) {
        Ok(file) => play_file(&file, volume),
        Err(e) => {
            tracing::warn!(target: "owlroom::audio", error = %e, "could not write the notification sound");
        }
    }
}

#[cfg(any(not(windows), test))]
fn file_in(folder: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    let file = folder.join("owlroom.wav");
    if !std::fs::read(&file).is_ok_and(|old| old == WAV) {
        std::fs::create_dir_all(folder)?;
        std::fs::write(&file, WAV)?;
    }
    Ok(file)
}

#[cfg(all(not(windows), not(target_os = "linux")))]
fn play_file(file: &std::path::Path, volume: f64) {
    crate::cesp::play_audio_file(file, volume);
}

/// Not every Linux has the same player.
#[cfg(target_os = "linux")]
fn play_file(file: &std::path::Path, volume: f64) {
    let has = |program: &str| which::which(program).is_ok();
    if has("paplay") || has("ffplay") || !has("canberra-gtk-play") {
        crate::cesp::play_audio_file(file, volume);
        return;
    }
    let mut player = crate::process::std_command("canberra-gtk-play");
    if let Ok(mut child) = player.arg("-f").arg(file).spawn() {
        std::thread::spawn(move || child.wait());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_calls_at_once_are_one_sound() {
        let start = Instant::now();
        let mut last = None;
        let mut starts_after = |ms| starts(&mut last, start + Duration::from_millis(ms));
        assert!(starts_after(0));
        assert!((1..10).all(|n| !starts_after(n * 50)));
        // Those in between don't put the next one off.
        assert!(starts_after(850));
        assert!(!starts_after(1000));
    }

    /// Windows plays nothing else without a decoder.
    #[test]
    fn the_file_is_plain_sound_and_small() {
        let number = |at: usize| u16::from_le_bytes([WAV[at], WAV[at + 1]]);
        assert_eq!((&WAV[..4], &WAV[8..16]), (&b"RIFF"[..], &b"WAVEfmt "[..]));
        assert_eq!((number(20), number(22), number(34)), (1, 1, 16));
        assert_eq!(&WAV[36..40], b"data");
        let samples = u32::from_le_bytes(WAV[40..HEAD].try_into().unwrap()) as usize;
        assert_eq!(samples, WAV.len() - HEAD);
        assert!(WAV.len() < 50_000, "{}", WAV.len());
        let rate = u32::from_le_bytes(WAV[24..28].try_into().unwrap());
        let length = Duration::from_secs_f64(samples as f64 / 2.0 / f64::from(rate));
        assert!(length >= LENGTH && length < LENGTH + Duration::from_millis(100));
    }

    #[test]
    fn a_lower_volume_is_quieter_and_made_once() {
        let loudest = |wav: &[u8]| {
            let samples = wav[HEAD..].as_chunks::<2>().0.iter();
            let samples = samples.map(|sample| i16::from_le_bytes(*sample).unsigned_abs());
            samples.max().unwrap()
        };
        assert_eq!(at_volume(1.0).as_ptr(), WAV.as_ptr());
        let half = at_volume(0.5);
        assert_eq!((half.len(), &half[..HEAD]), (WAV.len(), &WAV[..HEAD]));
        assert!(loudest(half).abs_diff(loudest(WAV) / 2) <= 1);
        assert_eq!(at_volume(0.49).as_ptr(), half.as_ptr());
        assert!(loudest(at_volume(0.001)) > 0);
    }

    #[test]
    fn the_file_for_a_player_is_written_once_and_put_right() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path().join("data");
        let file = file_in(&folder).unwrap();
        let written = || std::fs::metadata(&file).unwrap().modified().unwrap();
        let first = written();
        assert_eq!(file_in(&folder).unwrap(), file);
        assert_eq!(written(), first);
        std::fs::write(&file, "of an older version").unwrap();
        file_in(&folder).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), WAV);
    }

    /// `cargo test own_sound::tests::hear_it -- --ignored`
    #[test]
    #[ignore = "makes a sound"]
    fn hear_it() {
        for _ in 0..10 {
            play(1.0);
        }
        std::thread::sleep(LENGTH + Duration::from_millis(400));
    }
}
