use crate::media;
use serde::Deserialize;
use serde_json::Value;
use std::{path::Path, process::Command, sync::atomic::AtomicBool, time::Duration};

#[derive(Default)]
pub struct Lyrics {
    lines: Vec<Line>,
}
#[derive(Deserialize)]
struct Sheet {
    lines: Vec<Line>,
}
#[derive(Deserialize)]
struct Line {
    #[serde(rename = "start_ms")]
    start: f64,
    #[serde(default, rename = "end_ms")]
    end: Option<f64>,
    #[serde(default)]
    text: String,
    #[serde(default)]
    words: Vec<Word>,
}
#[derive(Deserialize)]
struct Word {
    #[serde(rename = "start_ms")]
    start: f64,
    #[serde(default, rename = "end_ms")]
    end: Option<f64>,
    text: String,
}

impl Lyrics {
    pub fn lrc(input: &str) -> Self {
        let mut lines = Vec::new();
        for raw in input.lines() {
            let mut text = raw.trim();
            let mut times = Vec::new();
            while let Some(rest) = text.strip_prefix('[') {
                let Some((tag, tail)) = rest.split_once(']') else {
                    break;
                };
                let Some((m, s)) = tag.split_once(':') else {
                    break;
                };
                let (Ok(m), Ok(s)) = (m.parse::<u32>(), s.parse::<f64>()) else {
                    break;
                };
                if !(0.0..60.0).contains(&s) {
                    break;
                }
                times.push(f64::from(m) * 60.0 + s);
                text = tail;
            }
            for start in times {
                lines.push(Line {
                    start,
                    end: None,
                    text: text.trim().into(),
                    words: Vec::new(),
                });
            }
        }
        Self::sorted(lines)
    }

    fn sorted(mut lines: Vec<Line>) -> Self {
        lines.retain(|l| l.start.is_finite() && l.start >= 0.0);
        lines.sort_by(|a, b| a.start.total_cmp(&b.start));
        Self { lines }
    }

    fn from_sheet(sheet: Sheet) -> Self {
        Self::sorted(
            sheet
                .lines
                .into_iter()
                .map(|mut line| {
                    line.start /= 1000.0;
                    line.end = line.end.map(|end| end / 1000.0);
                    for i in 0..line.words.len() {
                        let next = line
                            .words
                            .get(i + 1)
                            .map(|word| word.start / 1000.0)
                            .or(line.end);
                        let word = &mut line.words[i];
                        word.start /= 1000.0;
                        word.end = word.end.map(|end| end / 1000.0).or(next);
                    }
                    line
                })
                .collect(),
        )
    }

    fn record(record: &Value) -> Self {
        if let Some(sheet) = record["lyricsfile"]
            .as_str()
            .and_then(|s| serde_yaml::from_str::<Sheet>(s).ok())
        {
            let parsed = Self::from_sheet(sheet);
            if !parsed.lines.is_empty() {
                return parsed;
            }
        }
        Self::lrc(record["syncedLyrics"].as_str().unwrap_or(""))
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn has_word_sync(&self) -> bool {
        self.lines.iter().any(|line| {
            line.words.iter().any(|word| {
                !word.text.trim().is_empty()
                    && word.start.is_finite()
                    && word
                        .end
                        .is_some_and(|end| end.is_finite() && end > word.start)
            })
        })
    }

    pub fn load(path: &Path) -> Self {
        let local_yaml = std::fs::read_to_string(path.with_extension("lyricsfile.yaml"))
            .ok()
            .and_then(|raw| serde_yaml::from_str::<Sheet>(&raw).ok())
            .map(Self::from_sheet)
            .unwrap_or_default();
        if local_yaml.has_word_sync() {
            return local_yaml;
        }
        let cached = std::fs::read_to_string(path.with_extension("lyrics.json"))
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .map(|value| Self::record(&value))
            .unwrap_or_default();
        if cached.has_word_sync() {
            return cached;
        }
        if !local_yaml.is_empty() {
            return local_yaml;
        }
        if let Ok(lrc) = std::fs::read_to_string(path.with_extension("lrc")) {
            let local = Self::lrc(&lrc);
            if !local.is_empty() {
                return local;
            }
        }
        cached
    }

    pub fn adjacent_phrase_start(&self, time: f64, forward: bool) -> Option<f64> {
        let boundary = self
            .lines
            .partition_point(|line| line.start <= time + 0.001);
        let sung = |line: &&Line| !line.text.trim().is_empty() || !line.words.is_empty();
        let target = if forward {
            self.lines[boundary..].iter().find(sung)
        } else {
            let before = if self.active_phrase(time + 0.001).is_some() {
                boundary.saturating_sub(1)
            } else {
                boundary
            };
            self.lines[..before].iter().rev().find(sung)
        };
        target.map(|line| line.start)
    }

    pub fn active_phrase(&self, time: f64) -> Option<i64> {
        let next = self.lines.partition_point(|line| line.start <= time);
        let index = next.checked_sub(1)?;
        let line = &self.lines[index];
        let end = line
            .end
            .or_else(|| self.lines.get(next).map(|line| line.start))
            .unwrap_or(line.start + 5.0);
        (time < end && (!line.text.trim().is_empty() || !line.words.is_empty()))
            .then_some(index as i64)
    }

    pub fn entrance(&self, time: f64) -> f32 {
        let index = self.lines.partition_point(|line| line.start <= time);
        let Some(line) = index.checked_sub(1).and_then(|i| self.lines.get(i)) else {
            return 1.0;
        };
        let progress = ((time - line.start) / 0.19).clamp(0.0, 1.0) as f32;
        1.0 - (1.0 - progress).powi(3)
    }

    pub fn pause_progress(&self, time:f64)->Option<f32> {
        let next=self.lines.iter().find(|line|!line.text.trim().is_empty() && line.start>time)?;
        let previous=self.lines.iter().rev().find(|line|line.start<=time);
        let start=match previous {
            None=>0.0,
            Some(line) if line.text.trim().is_empty()=>line.start,
            Some(line)=>line.end.or_else(||line.words.last().and_then(|w|w.end)).unwrap_or(next.start),
        };
        if time<start || next.start<=start {return None;}
        Some(((time-start)/(next.start-start)).clamp(0.0,1.0) as f32)
    }

    pub fn at(&self, time: f64) -> (String, String, String) {
        let index = self.lines.partition_point(|l| l.start <= time);
        let next = self
            .lines
            .get(index)
            .map(|l| l.text.clone())
            .unwrap_or_default();
        let Some(line) = index.checked_sub(1).and_then(|i| self.lines.get(i)) else {
            return (String::new(), String::new(), next);
        };
        let end = line
            .end
            .or_else(|| self.lines.get(index).map(|l| l.start))
            .unwrap_or(line.start + 5.0);
        if time >= end {
            return (String::new(), String::new(), next);
        }
        let mut sung = String::new();
        let mut rest = String::new();
        let mut highlight = |text: &str, start: f64, end: f64| {
            let fraction = if end > start {
                ((time - start) / (end - start)).clamp(0.0, 1.0)
            } else {
                f64::from(u8::from(time >= start))
            };
            let count = (text.chars().count() as f64 * fraction).floor() as usize;
            sung.extend(text.chars().take(count));
            rest.extend(text.chars().skip(count));
        };
        if line.words.is_empty() {
            return (line.text.clone(), String::new(), next);
        } else {
            for word in &line.words {
                highlight(&word.text, word.start, word.end.unwrap_or(end));
            }
        }
        (sung, rest, next)
    }
}

pub fn search_words(query: &str, cancel: &AtomicBool) -> Vec<Value> {
    for endpoint in ["api/v2/search", "api/search"] {
        let result = media::run(
            Command::new("curl").args([
                "-fsSG",
                "--max-time",
                "6",
                "--user-agent",
                "Palco/0.1",
                &format!("https://lrclib.net/{endpoint}"),
                "--data-urlencode",
                &format!("q={query}"),
            ]),
            cancel,
            Duration::from_secs(7),
        );
        if let Some(records) = result
            .ok()
            .and_then(|body| serde_json::from_str::<Vec<Value>>(&body).ok())
        {
            return records;
        }
    }
    Vec::new()
}

fn normalize(value: &str) -> String {
    value
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn live_title(value: &str) -> (String, bool) {
    let name = normalize(value);
    for suffix in [" ao vivo", " live"] {
        if let Some(base) = name.strip_suffix(suffix) {
            return (base.to_owned(), true);
        }
    }
    (name, false)
}

fn artist_key(value: &str) -> String {
    normalize(value)
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            _ => c,
        })
        .collect()
}

fn duration_matches(record: f64, video: f64) -> bool {
    record > 0.0 && video > 0.0 && (record - video).abs() <= 2.0
}

pub fn match_sync(
    title: &str,
    channel: &str,
    seconds: f64,
    rows: &[Value],
    word: bool,
) -> Option<u64> {
    if !seconds.is_finite() || seconds <= 0.0 {
        return None;
    }
    let (base, suffix) = title
        .split_once(" (")
        .or_else(|| title.split_once(" ["))
        .unwrap_or((title, ""));
    let edition = normalize(suffix);
    if ["cover", "remix", "sped up", "slowed", "acústico"]
        .iter()
        .any(|marker| edition.contains(marker))
    {
        return None;
    }
    let channel = channel.trim_end_matches(" - Topic");
    let (artist, track) = base.split_once(" - ").unwrap_or((channel, base));
    let (track, marked_live) = live_title(track);
    let explicit_live = marked_live
        || edition.contains("ao vivo")
        || edition.split_whitespace().any(|w| w == "live");
    // An artist's named official performance can have a live catalog title even when the video omits "Ao Vivo".
    let named_performance = artist_key(channel) == artist_key(artist)
        && edition
            .strip_suffix(" vídeo oficial")
            .is_some_and(|name| !name.is_empty());
    rows.iter().find_map(|row| {
        let eligible = if word {
            row["hasWordSync"].as_bool() == Some(true)
        } else {
            row["hasSyncedLyrics"].as_bool() == Some(true)
                || row["syncedLyrics"]
                    .as_str()
                    .is_some_and(|s| !s.trim().is_empty())
        };
        if !eligible
            || row["instrumental"].as_bool() == Some(true)
            || !row["duration"]
                .as_f64()
                .is_some_and(|d| duration_matches(d, seconds))
        {
            return None;
        }
        let (candidate, live) = live_title(row["trackName"].as_str()?);
        if candidate == track
            && artist_key(row["artistName"].as_str()?) == artist_key(artist)
            && (live == explicit_live || (live && named_performance))
        {
            row["id"].as_u64()
        } else {
            None
        }
    })
}

pub fn save_match(path: &Path, id: u64, word: bool, cancel: &AtomicBool) -> std::io::Result<()> {
    let body = media::run(
        Command::new("curl").args([
            "-fsS",
            "--max-time",
            "10",
            "--user-agent",
            "Palco/0.1",
            &format!("https://lrclib.net/api/get/{id}"),
        ]),
        cancel,
        Duration::from_secs(12),
    )?;
    let record = serde_json::from_str(&body)?;
    let lyrics = Lyrics::record(&record);
    if lyrics.is_empty() || (word && !lyrics.has_word_sync()) {
        return Err(std::io::Error::other(
            "Registro sem a sincronização indicada",
        ));
    }
    save_record(path, &record)
}

fn save_record(path: &Path, record: &Value) -> std::io::Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    serde_json::to_writer(&mut file, record)?;
    file.persist(path.with_extension("lyrics.json"))?;
    Ok(())
}

pub fn fetch(
    path: &Path,
    title: &str,
    artist: &str,
    duration: f64,
    cancel: &AtomicBool,
) -> std::io::Result<()> {
    let read = |endpoint: &str, params: &[String]| -> std::io::Result<Value> {
        let body = media::run(
            Command::new("curl")
                .args([
                    "-fsSG",
                    "--max-time",
                    "12",
                    "--user-agent",
                    "Palco/0.1 (Linux karaoke)",
                    &format!("https://lrclib.net{endpoint}"),
                ])
                .args(params),
            cancel,
            Duration::from_secs(15),
        )?;
        serde_json::from_str(&body).map_err(std::io::Error::other)
    };
    let params = [
        "--data-urlencode".into(),
        format!("track_name={title}"),
        "--data-urlencode".into(),
        format!("artist_name={artist}"),
    ];
    let records = read("/api/v2/search", &params).or_else(|_| read("/api/search", &params))?;
    let matches = records.as_array().into_iter().flatten().filter(|row| {
        row["trackName"]
            .as_str()
            .is_some_and(|s| s.to_lowercase() == title.to_lowercase())
            && row["artistName"]
                .as_str()
                .is_some_and(|s| s.to_lowercase() == artist.to_lowercase())
            && row["duration"]
                .as_f64()
                .is_some_and(|d| duration_matches(d, duration))
            && row["instrumental"].as_bool() != Some(true)
    });
    let id = matches
        .max_by_key(|row| row["hasWordSync"].as_bool().unwrap_or(false))
        .and_then(|row| row["id"].as_u64())
        .ok_or_else(|| std::io::Error::other("Sem letra compatível"))?;
    let record = read(&format!("/api/get/{id}"), &[])?;
    if Lyrics::record(&record).lines.is_empty() {
        return Err(std::io::Error::other("Sem sincronização"));
    }
    save_record(path, &record)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recognizes_lrclib_words_with_only_start_times() {
        let yaml = "lines:\n- text: sol mar\n  start_ms: 1000\n  end_ms: 3000\n  words:\n  - {text: 'sol ', start_ms: 1000}\n  - {text: mar, start_ms: 2000}";
        let lyrics =
            Lyrics::record(&serde_json::json!({"lyricsfile":yaml,"syncedLyrics":"[00:01]sol mar"}));
        assert!(lyrics.has_word_sync());
        assert_eq!(lyrics.at(2.5).0, "sol m");
    }

    #[test]
    fn resync_selects_adjacent_sung_phrases_and_skips_blank_markers() {
        let lyrics = Lyrics::lrc("[00:01]primeira\n[00:03]\n[00:05]segunda\n[00:08]terceira");
        assert_eq!(lyrics.adjacent_phrase_start(2.0, true), Some(5.0));
        assert_eq!(lyrics.adjacent_phrase_start(6.0, false), Some(1.0));
        assert_eq!(lyrics.adjacent_phrase_start(4.0, false), Some(1.0));
        assert_eq!(lyrics.adjacent_phrase_start(8.0, false), Some(5.0));
        assert_eq!(lyrics.adjacent_phrase_start(8.0, true), None);
        assert_eq!(lyrics.adjacent_phrase_start(1.0, false), None);
    }

    #[test]
    fn badge_matches_live_catalog_alias_for_the_official_202_second_video() {
        let rows = vec![
            serde_json::json!({"id":8806866,"trackName":"Infiel (Ao Vivo)","artistName":"Marilia Mendonça","duration":202,"hasWordSync":true}),
        ];
        let title = "Marília Mendonça - Infiel (Agora é Que São Elas - Vídeo Oficial)";
        assert_eq!(
            match_sync(title, "Marília Mendonça", 202.0, &rows, true),
            Some(8806866)
        );
        assert_eq!(
            match_sync(title, "Marília Mendonça", 204.0, &rows, true),
            Some(8806866)
        );
        assert_eq!(
            match_sync(title, "Marília Mendonça", 205.0, &rows, true),
            None
        );
        assert_eq!(match_sync(title, "Outro Canal", 202.0, &rows, true), None);
    }

    #[test]
    fn lyricsfile_highlights_partial_words_in_milliseconds() {
        let yaml = "lines:\n  - text: luz\n    start_ms: 1000\n    end_ms: 2000\n    words:\n      - {text: luz, start_ms: 1000, end_ms: 2000}";
        let lyrics = Lyrics::from_sheet(serde_yaml::from_str(yaml).unwrap());
        assert_eq!(lyrics.at(1.5), ("l".into(), "uz".into(), "".into()));
        assert!(lyrics.at(2.0).0.is_empty());
        assert!(lyrics.has_word_sync());
        assert!(!Lyrics::lrc("[00:01.00]luz").has_word_sync());
    }

    #[test]
    fn follows_playback_even_after_seek() {
        let lyrics = Lyrics::lrc("[00:01.00]sol mar\n[00:03.00]lua");
        assert_eq!(lyrics.at(2.2), ("sol mar".into(), "".into(), "lua".into()));
        assert_eq!(lyrics.at(0.5).2, "sol mar");
        assert_eq!(lyrics.at(3.0).0, "lua");
        assert_eq!(lyrics.active_phrase(2.9), Some(0));
        assert_eq!(lyrics.active_phrase(3.0), Some(1));
        assert_eq!(lyrics.active_phrase(8.0), None);
        assert_eq!(lyrics.entrance(3.0), 0.0);
        assert_eq!(lyrics.entrance(3.2), 1.0);
    }
}

pub fn ensure(track: &media::Track, cancel: &AtomicBool) -> std::io::Result<()> {
    let path = &track.path;
    let existing = Lyrics::load(path);
    if existing.has_word_sync() {
        return Ok(());
    }
    let info = media::recover_video_info(path, cancel).unwrap_or_default();
    let title = info["track"]
        .as_str()
        .or_else(|| info["title"].as_str())
        .unwrap_or(&track.title);
    let title = title
        .split(" (")
        .next()
        .unwrap_or(title)
        .split(" [")
        .next()
        .unwrap_or(title)
        .trim();
    let (artist, title) = if let Some(artist) = info["artist"].as_str() {
        (artist, title)
    } else if let Some((artist, title)) = title.split_once(" - ") {
        (artist.trim(), title.trim())
    } else {
        (
            info["channel"]
                .as_str()
                .unwrap_or("")
                .trim_end_matches(" - Topic"),
            title,
        )
    };
    if title.is_empty() || artist.is_empty() {
        return Err(std::io::Error::other("Título e artista indisponíveis"));
    }
    let duration = media::duration(path, cancel)?;
    let original_title = info["title"].as_str().unwrap_or(&track.title);
    let channel = info["channel"].as_str().unwrap_or(artist);
    let rows = search_words(&format!("{title} {artist}"), cancel);
    if let Some(id) = match_sync(original_title, channel, duration, &rows, true) {
        if save_match(path, id, true, cancel).is_ok() {
            return Ok(());
        }
    }
    if !existing.is_empty() {
        return Ok(());
    }
    fetch(path, title, artist, duration, cancel)
}

#[cfg(test)]
mod pause_tests {
    use super::*;
    #[test] fn fills_only_in_known_gaps_and_resets_on_the_next_line() {
        let lyrics=Lyrics::lrc("[00:02]primeira\n[00:04]\n[00:08]segunda");
        assert_eq!(lyrics.pause_progress(1.0),Some(0.5));
        assert_eq!(lyrics.pause_progress(3.0),None);
        assert_eq!(lyrics.pause_progress(6.0),Some(0.5));
        assert_eq!(lyrics.pause_progress(8.0),None);
        assert_eq!(lyrics.at(3.0).0,"primeira");
        assert!(lyrics.at(3.0).1.is_empty());
    }
}
