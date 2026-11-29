#[cfg(target_os = "linux")]
use std::io::Write;
use std::{
    io::Read,

    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc,
    },
    thread,
    time::Duration,
};

struct Signal {
    active: AtomicBool,
    rms: AtomicU32,
    gain: AtomicU32,
    gate: AtomicU32,
    pitch: AtomicU32,
}

pub struct Mic(Arc<Signal>, String);
impl Mic {
    pub fn start(device: String) -> Self {
        let level = Arc::new(Signal {
            active: AtomicBool::new(false),
            rms: AtomicU32::new(0),
            gain: AtomicU32::new(1.0f32.to_bits()),
            gate: AtomicU32::new(0.008f32.to_bits()),
            pitch: AtomicU32::new(0),
        });
        let output = level.clone();
        let label = if device == "default" {
            "Entrada padrão do sistema".into()
        } else {
            device.clone()
        };
        // O retorno de voz não espera pela análise de afinação.
        let (analysis, analysis_frames) = std::sync::mpsc::sync_channel::<[f32;1024]>(1);
        let weak=Arc::downgrade(&output);
        thread::spawn(move || {
            while let Ok(samples)=analysis_frames.recv() {
                let Some(signal)=weak.upgrade() else {break;};
                let rms=(samples.iter().map(|v|v*v).sum::<f32>()/samples.len() as f32).sqrt()
                    *f32::from_bits(signal.gain.load(Ordering::Relaxed));
                let pitch=if rms>=f32::from_bits(signal.gate.load(Ordering::Relaxed)) {
                    yin_with_threshold(&samples,0.24).unwrap_or(0.0)
                } else {0.0};
                signal.rms.store(rms.to_bits(),Ordering::Relaxed);
                signal.pitch.store(pitch.to_bits(),Ordering::Relaxed);
            }
        });
        // Uma fila curta absorve variações de agendamento sem cortar blocos da voz.
        #[cfg(target_os = "linux")]
        let monitor = {
            let index = if std::env::var("PALCO_MIC_2").ok().as_deref() == Some(device.as_str()) { 1 } else { 0 };
            let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(4);
            thread::spawn(move || {
                let mut child: Option<std::process::Child> = None;
                let mut filter = crate::audio::Monitor::default();
                let mut direct_noise=crate::audio::DirectNoise::default();
                while let Ok(frame) = rx.recv() {
                    if crate::audio::direct_monitor_active() {
                        direct_noise.frame(&frame,index);
                        if let Some(mut player)=child.take() { let _=player.kill(); let _=player.wait(); }
                        continue;
                    }
                    if child.is_none() {
                        child = Command::new("paplay")
                            .args(["--raw", "--rate=16000", "--channels=1", "--format=s16le",
                                   "--latency-msec=40", "--volume=65536", "--stream-name=Microfone Palco",
                                   &format!("--client-name=PalcoMicrofone{}",index+1)])
                            .stdin(Stdio::piped()).spawn().ok();
                    }
                    if let Some(player) = child.as_mut() {
                        if player.stdin.as_mut().map(|input| input.write_all(&filter.frame(&frame, index)).is_err()).unwrap_or(true) {
                            let _ = player.kill();
                            let _ = player.wait();
                            child = None;
                        }
                    }
                }
                if let Some(mut player) = child { let _ = player.kill(); let _ = player.wait(); }
            });
            tx
        };
        thread::spawn(move || {
            while Arc::strong_count(&output) > 1 {
                let (backend, source) = if cfg!(target_os = "macos") {
                    ("avfoundation", format!("none:{device}"))
                } else {
                    ("alsa", device.clone())
                };
                let child = Command::new("ffmpeg")
                    .args([
                        "-nostdin", "-v", "error", "-f", backend, "-i", &source, "-ac", "1", "-ar",
                        "16000", "-f", "s16le", "pipe:1",
                    ])
                    .stdout(Stdio::piped())
                    .spawn();
                if let Ok(mut child) = child {
                    if let Some(mut stream) = child.stdout.take() {
                        let mut frame = [0u8; 512];
                        let mut samples = [0.0; 1024];
                        while Arc::strong_count(&output) > 1
                            && stream.read_exact(&mut frame).is_ok()
                        {
                            #[cfg(target_os = "linux")]
                            let _ = monitor.send(frame.to_vec());
                            samples.copy_within(256.., 0);
                            for (dest, pair) in samples[768..].iter_mut().zip(frame.chunks_exact(2)) {
                                *dest = i16::from_le_bytes([pair[0], pair[1]]) as f32 / 32768.0;
                            }
                            output.active.store(true, Ordering::Relaxed);
                            let _ = analysis.try_send(samples);
                        }
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                }
                output.rms.store(0, Ordering::Relaxed);
                output.active.store(false, Ordering::Relaxed);
                output.pitch.store(0, Ordering::Relaxed);
                thread::sleep(Duration::from_secs(1));
            }
        });
        Self(level, label)
    }

    pub fn device(&self) -> &str {
        &self.1
    }

    pub fn active(&self) -> bool {
        self.0.active.load(Ordering::Relaxed)
    }

    pub fn configure(&self, gain_db: i32, sensitivity: i32) {
        self.0.gain.store(
            10f32.powf(gain_db as f32 / 20.0).to_bits(),
            Ordering::Relaxed,
        );
        self.0
            .gate
            .store(Self::threshold(sensitivity).to_bits(), Ordering::Relaxed);
    }

    pub fn threshold(sensitivity: i32) -> f32 {
        0.008 * 2f32.powf((5 - sensitivity) as f32 / 2.0)
    }

    pub fn level(&self) -> f32 {
        f32::from_bits(self.0.rms.load(Ordering::Relaxed))
    }

    pub fn pitch(&self) -> f32 {
        f32::from_bits(self.0.pitch.load(Ordering::Relaxed))
    }
}

/// Cumulative mean normalized difference, using a fixed integration window.
fn yin(samples: &[f32; 1024]) -> Option<f32> {
    yin_with_threshold(samples, 0.15)
}

fn yin_with_threshold(samples: &[f32; 1024], threshold: f32) -> Option<f32> {
    let mut difference = [1.0f32; 290];
    let mut cumulative = 0.0;
    for lag in 1..difference.len() {
        let sum = (0..512)
            .map(|i| {
                let delta = samples[i] - samples[i + lag];
                delta * delta
            })
            .sum::<f32>();
        cumulative += sum;
        if cumulative > 0.0 {
            difference[lag] = sum * lag as f32 / cumulative;
        }
    }
    (13..difference.len() - 1)
        .find(|&lag| difference[lag] < threshold && difference[lag] <= difference[lag + 1])
        .map(|lag| 16000.0 / lag as f32)
}

pub fn reference(
    wav: &std::path::Path,
    cancel: &std::sync::atomic::AtomicBool,
) -> std::io::Result<()> {
    use std::{io::Write, sync::atomic::Ordering};
    let mut child = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(wav)
        .args(["-ac", "1", "-ar", "16000", "-f", "s16le", "pipe:1"])
        .stdout(Stdio::piped())
        .spawn()?;
    let result = (|| {
        let mut stream = child.stdout.take().expect("stdout configurado");
        let mut raw = [0u8; 2048];
        let mut samples = [0.0; 1024];
        let mut file =
            tempfile::NamedTempFile::new_in(wav.parent().unwrap_or(std::path::Path::new(".")))?;
        let mut frame = 0;
        while !cancel.load(Ordering::Relaxed) {
            match stream.read_exact(&mut raw) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Err(error) => return Err(error),
            }
            for (dest, bytes) in samples.iter_mut().zip(raw.chunks_exact(2)) {
                *dest = i16::from_le_bytes([bytes[0], bytes[1]]) as f32 / 32768.0;
            }
            let level = (samples.iter().map(|v| v * v).sum::<f32>() / 1024.0).sqrt();
            if level > 0.004 {
                if let Some(hz) = yin(&samples) {
                    writeln!(file, "{} {hz}", (frame as f64 + 0.5) * 0.064)?;
                }
            }
            frame += 1;
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(std::io::Error::other("Análise cancelada"));
        }
        if !child.wait()?.success() {
            return Err(std::io::Error::other("Falha ao decodificar voz isolada"));
        }
        file.persist(wav.with_extension("pitch-v2"))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

pub fn melody(path: &std::path::Path) -> Vec<(f64, f32)> {
    std::fs::read_to_string(path.with_extension("pitch-v2"))
        .or_else(|_| std::fs::read_to_string(path))
        .ok()
        .into_iter()
        .flat_map(|raw| {
            raw.lines()
                .filter_map(|line| {
                    let (time, hz) = line.split_once(' ')?;
                    Some((time.parse().ok()?, hz.parse().ok()?))
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

pub fn semitone(hz: f32) -> f32 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

pub struct NoteBar {
    pub start: f64,
    pub end: f64,
    pub note: f32,
}

pub fn note_bars(melody: &[(f64, f32)]) -> Vec<NoteBar> {
    let mut bars: Vec<NoteBar> = Vec::new();
    for &(time, hz) in melody {
        if !hz.is_finite() || hz <= 0.0 {
            continue;
        }
        let note = semitone(hz).round();
        if let Some(last) = bars.last_mut() {
            if time - last.end <= 0.045 && (note - last.note).abs() <= 1.0 {
                last.end = time + 0.064;
                continue;
            }
        }
        bars.push(NoteBar {
            start: time,
            end: time + 0.064,
            note,
        });
    }
    bars
}

#[derive(Clone,Copy,Debug)]
pub struct HitSegment { pub start:f64, pub end:f64, pub note:f32, pub player:usize }
pub fn record_hit(hits:&mut Vec<HitSegment>,bar:&NoteBar,player:usize,previous:f64,now:f64) {
    let from=previous.max(bar.start);let to=now.min(bar.end);
    if to<=from {return;}
    if let Some(last)=hits.iter_mut().rev().find(|h|h.player==player) {
        if (last.end-from).abs()<0.000001 && (last.note-bar.note).abs()<0.01 {
            last.end=to;return;
        }
    }
    hits.push(HitSegment{start:from,end:to,note:bar.note,player});
}

#[cfg(test)]
pub fn note_fill(progress: f32, bar: &NoteBar, previous: f64, now: f64) -> f32 {
    let covered = (now.min(bar.end) - previous.max(bar.start)).max(0.0);
    let next = progress as f64 + covered / (bar.end - bar.start);
    if next >= 1.0 - 1e-6 {
        1.0
    } else {
        next as f32
    }
}

pub fn visible_bars(bars: &[NoteBar], start: f64, end: f64) -> &[NoteBar] {
    let first = bars.partition_point(|bar| bar.end <= start);
    let last = first + bars[first..].partition_point(|bar| bar.start < end);
    &bars[first..last]
}

pub fn matches_pitch(actual: f32, target: f32) -> bool {
    if actual <= 0.0 || target <= 0.0 {
        return false;
    }
    let octaves = (actual / target).log2();
    (octaves - octaves.round()).abs() <= 0.24
}

fn pitch_credit(actual: f32, target: f32) -> f32 {
    if !actual.is_finite() || !target.is_finite() || actual <= 0.0 || target <= 0.0 {
        return 0.0;
    }
    let octaves = (actual / target).log2();
    let cents = (octaves - octaves.round()).abs() * 1200.0;
    (1.0 - (cents - 120.0).max(0.0) / 300.0).clamp(0.0, 1.0)
}

pub fn target_at(melody: &[(f64, f32)], time: f64) -> Option<f32> {
    let index = melody.partition_point(|(stamp, _)| *stamp < time);
    melody
        .get(index)
        .into_iter()
        .chain(index.checked_sub(1).and_then(|i| melody.get(i)))
        .filter(|(stamp, _)| (stamp - time).abs() <= 0.075)
        .min_by(|(a, _), (b, _)| (a - time).abs().total_cmp(&(b - time).abs()))
        .map(|(_, hz)| *hz)
}

pub fn nearby_notes(melody: &[(f64, f32)], time: f64) -> &[(f64, f32)] {
    let first = melody.partition_point(|(stamp, _)| *stamp < time - 0.18);
    let last = first + melody[first..].partition_point(|(stamp, _)| *stamp <= time + 0.12);
    &melody[first..last]
}

#[derive(Clone, Copy, Default)]
pub struct PhraseScore {
    expected: u32,
    credit: f32,
}

impl PhraseScore {
    pub fn sample(&mut self, pitch: f32, targets: &[(f64, f32)], melodic: bool) {
        if melodic && targets.is_empty() {
            return;
        }
        self.expected += 1;
        self.credit += if melodic {
            targets
                .iter()
                .map(|&(_, hz)| pitch_credit(pitch, hz))
                .fold(0.0, f32::max)
        } else if pitch > 0.0 {
            1.0
        } else {
            0.0
        };
    }

    pub fn finish(&mut self) -> Option<f32> {
        let phrase = std::mem::take(self);
        (phrase.expected >= 3).then(|| phrase.credit / phrase.expected as f32)
    }
}

#[derive(Clone, Copy, Default)]
pub struct Score {
    pub points: u32,
    pub combo: u32,
    pub feedback: &'static str,
}
impl Score {
    pub fn evaluate(&mut self, participation: f32) {
        if participation < 0.15 {
            self.combo = 0;
            self.feedback = "OPS!";
            return;
        }
        self.combo += 1;
        self.points +=
            (100.0 * participation.min(1.0)).round() as u32 * (1 + (self.combo / 5).min(4));
        self.feedback = if participation >= 0.9 {
            "PERFEITO!"
        } else if participation >= 0.75 {
            "INCRÍVEL!"
        } else if participation >= 0.55 {
            "ÓTIMO!"
        } else {
            "BOA!"
        };
    }
}

/// Simulate the original using the same pitch windows, phrase boundaries and combo.
pub fn original_score(melody: &[(f64, f32)], phrase_at: impl Fn(f64) -> Option<i64>) -> u32 {
    let Some(&(end, _)) = melody.last() else {
        return 0;
    };
    let mut score = Score::default();
    let mut phrase = PhraseScore::default();
    let mut previous = None;
    for frame in 0..=((end / 0.064).ceil() as usize) {
        let time = frame as f64 * 0.064;
        let current = phrase_at(time);
        if current != previous {
            if let Some(accuracy) = phrase.finish() {
                score.evaluate(accuracy);
            }
            previous = current;
        }
        if current.is_some() {
            let notes = nearby_notes(melody, time);
            if let Some(pitch) = target_at(melody, time) {
                phrase.sample(pitch, notes, true);
            }
        }
    }
    if let Some(accuracy) = phrase.finish() {
        score.evaluate(accuracy);
    }
    score.points
}

pub fn difficulty_multiplier(original: u32) -> f64 {
    if original == 0 {
        1.0
    } else {
        10_000.0 / f64::from(original)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_reference_normalizes_to_ten_thousand() {
        let melody = (0..48)
            .map(|i| (i as f64 * 0.064, 440.0))
            .collect::<Vec<_>>();
        let original = original_score(&melody, |time| Some(time.floor() as i64));
        assert_eq!(original, 300);
        assert_eq!(
            (f64::from(original) * difficulty_multiplier(original)).round(),
            10_000.0
        );
        assert_eq!(difficulty_multiplier(0), 1.0);
    }

    #[test]
    fn fill_counts_both_edges_and_preserves_partial_credit() {
        let bar = NoteBar {
            start: 1.0,
            end: 1.064,
            note: 69.0,
        };
        let partial = note_fill(0.0, &bar, 0.99, 1.032);
        assert!((partial - 0.5).abs() < 1e-6);
        assert_eq!(note_fill(partial, &bar, 1.032, 1.08), 1.0);
        assert_eq!(note_fill(partial, &bar, 1.08, 1.10), partial);
    }

    #[test]
    fn short_detected_notes_remain_visible() {
        let bars = note_bars(&[(1.0, 440.0), (1.128, 550.0)]);
        assert_eq!(visible_bars(&bars, 0.0, 2.0).len(), 2);
    }

    #[test]
    fn long_note_keeps_its_identity_until_the_tail_exits() {
        let melody = (0..64)
            .map(|i| (i as f64 * 0.064, 440.0))
            .collect::<Vec<_>>();
        let bars = note_bars(&melody);
        assert_eq!(visible_bars(&bars, 1.0, 7.0)[0].start, 0.0);
        assert_eq!(visible_bars(&bars, 4.0, 10.0)[0].start, 0.0);
        assert!(visible_bars(&bars, 4.1, 10.1).is_empty());
    }
    #[test]
    fn detects_known_pitch() {
        let samples =
            std::array::from_fn(|i| (std::f32::consts::TAU * 440.0 * i as f32 / 16000.0).sin());
        assert!((yin(&samples).unwrap() - 440.0).abs() < 12.0);
        assert!(matches_pitch(440.0, 220.0));
        assert!(matches_pitch(440.0, 392.0));
        assert!(!matches_pitch(440.0, 330.0));
    }
    #[test]
    fn scoring_uses_pitch_across_samples_and_skips_reference_gaps() {
        let mut phrase = PhraseScore::default();
        for _ in 0..4 {
            phrase.sample(440.0, &[(0.0, 220.0)], true);
            phrase.sample(330.0, &[(0.0, 220.0)], true);
            phrase.sample(440.0, &[], true);
        }
        assert_eq!(phrase.finish(), Some(0.5));
        let nearby = pitch_credit(440.0 * 2_f32.powf(1.0 / 12.0), 440.0);
        assert_eq!(nearby, 1.0);
        assert!(pitch_credit(440.0 * 2_f32.powf(2.0 / 12.0), 440.0) > 0.7);
        assert_eq!(pitch_credit(880.0, 440.0), 1.0);
        assert_eq!(pitch_credit(0.0, 440.0), 0.0);
        assert_eq!(phrase.finish(), None);
        let notes = [(0.75, 330.0), (0.84, 440.0), (1.05, 330.0)];
        for _ in 0..3 {
            phrase.sample(440.0, nearby_notes(&notes, 1.0), true);
        }
        assert_eq!(phrase.finish(), Some(1.0));
        assert_eq!(target_at(&[(1.0, 220.0), (1.06, 440.0)], 1.05), Some(440.0));
        assert_eq!(target_at(&[(1.0, 220.0)], 1.5), None);
    }
    #[test]
    fn battle_scores_are_independent_and_never_decrease() {
        let mut scores = [Score::default(); 2];
        for _ in 0..6 {
            scores[0].evaluate(1.0);
            scores[1].evaluate(0.0);
        }
        assert!(scores[0].points > 600);
        assert_eq!(scores[1].points, 0);
        let previous = scores[0].points;
        scores[0].evaluate(0.0);
        assert_eq!(scores[0].points, previous);
        assert_eq!(scores[0].combo, 0);
    }
}

#[cfg(test)]
mod battle_tests {
    use super::*;
    #[test]
    fn battle_scores_each_microphone_independently() {
        let targets = [(0.0, 440.0)];
        let mut phrases = [PhraseScore::default(); 2];
        for _ in 0..20 {
            phrases[0].sample(0.0, &targets, true);
            phrases[1].sample(440.0, &targets, true);
        }
        let mut scores = [Score::default(); 2];
        for (score, phrase) in scores.iter_mut().zip(&mut phrases) {
            score.evaluate(phrase.finish().unwrap());
        }
        assert_eq!(scores[0].points, 0);
        assert!(scores[1].points > 0);
    }
    #[test]
    fn low_line_signal_passes_normal_sensitivity() {
        let signal = 0.01477;
        assert!(signal < Mic::threshold(1));
        assert!(signal > Mic::threshold(5));
    }
}

#[cfg(test)]
mod hit_segment_tests {
    use super::*;
    #[test] fn keeps_missed_parts_empty_and_player_hits_separate() {
        let bar=NoteBar{start:1.0,end:2.0,note:69.0};let mut hits=Vec::new();
        record_hit(&mut hits,&bar,0,0.9,1.2);
        record_hit(&mut hits,&bar,1,1.0,1.1);
        record_hit(&mut hits,&bar,0,1.2,1.3);
        record_hit(&mut hits,&bar,0,1.6,1.7);
        assert_eq!(hits.len(),3);
        assert_eq!((hits[0].start,hits[0].end),(1.0,1.3));
        assert_eq!((hits[1].player,hits[1].end),(1,1.1));
        assert_eq!(hits[2].start,1.6);
        assert!(hits.iter().all(|h|h.end<bar.end));
    }
}
