use serde_json::Value;
use std::{
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

pub struct Job(Arc<AtomicBool>);
impl Job {
    pub fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }
    pub fn token(&self) -> Arc<AtomicBool> {
        self.0.clone()
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

pub fn run(command: &mut Command, cancel: &AtomicBool, timeout: Duration) -> io::Result<String> {
    use std::io::Read;
    use std::os::unix::process::CommandExt;
    command.process_group(0);
    let errors = tempfile::tempfile()?;
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(errors.try_clone()?)
        .spawn()?;
    let output = child.stdout.take().expect("stdout configurado");
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        output.take(4 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > 4 * 1024 * 1024 {
            return Err(io::Error::other("Resposta muito grande"));
        }
        String::from_utf8(bytes).map_err(io::Error::other)
    });
    let start = Instant::now();
    let result = loop {
        if cancel.load(Ordering::Relaxed) || start.elapsed() >= timeout {
            // The separate process group also contains a downloader's FFmpeg child.
            unsafe {
                libc::kill(-(child.id() as i32), libc::SIGKILL);
            }
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::other("Operação cancelada ou tempo esgotado"));
        }
        if let Some(status) = child.try_wait()? {
            break status;
        }
        std::thread::sleep(Duration::from_millis(40));
    };
    if !result.success() {
        use std::io::{Seek, SeekFrom};
        let mut errors = errors;
        let length = errors.metadata()?.len();
        errors.seek(SeekFrom::Start(length.saturating_sub(8192)))?;
        let mut bytes = Vec::new();
        errors.read_to_end(&mut bytes)?;
        let output = String::from_utf8_lossy(&bytes);
        eprint!("{output}");
        let message = output
            .lines()
            .rev()
            .find(|line| line.starts_with("ERROR:"))
            .or_else(|| output.lines().rev().find(|line| !line.trim().is_empty()))
            .map(|line| line.chars().take(220).collect::<String>())
            .unwrap_or_else(|| format!("Processo terminou com {result}"));
        return Err(io::Error::other(message));
    }
    reader
        .join()
        .map_err(|_| io::Error::other("Leitura interrompida"))?
}

#[derive(Clone, Debug)]
pub struct Track {
    pub title: String,
    pub path: PathBuf,
}

pub fn library(path: &Path) -> Vec<Track> {
    let mut items: Vec<_> = std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|p| {
            p.is_file()
                && p.extension().and_then(|s| s.to_str()).is_some_and(|s| {
                    ["mp4", "mkv", "webm", "mp3", "flac", "wav"]
                        .contains(&s.to_ascii_lowercase().as_str())
                })
        })
        .filter_map(|path| {
            Some(Track {
                title: video_info(&path)
                    .and_then(|info| info["title"].as_str().map(str::to_owned))
                    .unwrap_or(path.file_stem()?.to_str()?.into()),
                path: path.clone(),
            })
        })
        .filter(|t| !t.title.ends_with(".instrumental") && !t.title.ends_with(".vocals"))
        .collect();
    items.sort_by(|a, b| a.title.cmp(&b.title));
    items
}

#[derive(serde::Deserialize)]
struct CatalogTrack {
    catalog: CatalogSong,
    youtube: CatalogVideo,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CatalogSong {
    artist: String,
    title: String,
}

#[derive(serde::Deserialize)]
struct CatalogVideo {
    id: String,
}

pub fn catalog_library(folder: &Path) -> io::Result<Vec<Track>> {
    let catalog = std::fs::File::open(folder.join("catalog.json"))?;
    let rows: Vec<CatalogTrack> = serde_json::from_reader(io::BufReader::new(catalog))?;
    let mut videos = std::collections::HashMap::new();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("mp4") || !path.is_file() {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        if stem.starts_with('.') {
            continue;
        }
        if let Some((_, id)) = stem
            .strip_suffix(']')
            .and_then(|name| name.rsplit_once(" ["))
        {
            videos.insert(id.to_owned(), path);
        }
    }
    let mut tracks = Vec::new();
    for row in rows {
        if let Some(path) = videos.remove(&row.youtube.id) {
            tracks.push(Track {
                title: format!("{} - {}", row.catalog.artist, row.catalog.title),
                path,
            });
        }
    }
    tracks.sort_by(|a, b| a.title.cmp(&b.title));
    Ok(tracks)
}

#[cfg(target_os = "macos")]
pub fn choose_catalog_folder() -> io::Result<Option<PathBuf>> {
    let script = r#"
try
    return POSIX path of (choose folder with prompt "Selecione a pasta com o catalog.json e as músicas do Palco.")
on error number -128
    return ""
end try
"#;
    let output = Command::new("/usr/bin/osascript")
        .args(["-e", script])
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }
    let folder = String::from_utf8(output.stdout).map_err(io::Error::other)?;
    let folder = folder.trim_end_matches(['\r', '\n']);
    Ok((!folder.is_empty()).then(|| PathBuf::from(folder)))
}

#[derive(Clone, Debug)]
pub struct ResultItem {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub duration: u64,
    pub word_sync: Option<u64>,
    pub line_sync: Option<u64>,
    pub thumbnail: Option<Arc<tempfile::TempPath>>,
}

fn downloader() -> Command {
    let preferred = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| home.join(".local/bin/yt-dlp"))
        .filter(|path| path.is_file());
    let mut command = Command::new(preferred.unwrap_or_else(|| PathBuf::from("yt-dlp")));
    if let Some(deno) = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| home.join(".local/bin/deno"))
        .filter(|path| path.is_file())
    {
        command
            .arg("--js-runtimes")
            .arg(format!("deno:{}", deno.display()));
    }
    command
}

pub fn search(query: &str, cancel: &AtomicBool) -> io::Result<Vec<ResultItem>> {
    let output = run(
        downloader().args([
            "--ignore-config",
            "--flat-playlist",
            "--dump-json",
            "--socket-timeout",
            "8",
            "--",
            &format!("ytsearch20:{query}"),
        ]),
        cancel,
        Duration::from_secs(30),
    )?;
    let mut items: Vec<ResultItem> = output
        .lines()
        .filter_map(|line| {
            let value: Value = serde_json::from_str(line).ok()?;
            let id = value["id"].as_str()?;
            if !youtube_id(id) {
                return None;
            }
            Some(ResultItem {
                id: id.into(),
                title: value["title"].as_str()?.into(),
                channel: value["channel"].as_str().unwrap_or("").into(),
                duration: value["duration"].as_f64().unwrap_or(0.0) as u64,
                thumbnail: None,
                word_sync: None,
                line_sync: None,
            })
        })
        .collect();
    let channel = items.first().map_or("", |item| item.channel.trim());
    let lyrics_query = if channel.is_empty() {
        query.to_owned()
    } else {
        format!("{} {channel}", query.trim())
    };
    let lyrics = if items.is_empty() || cancel.load(Ordering::Relaxed) {
        Vec::new()
    } else {
        crate::lyrics::search_words(&lyrics_query, cancel)
    };
    for item in &mut items {
        item.word_sync = crate::lyrics::match_sync(
            &item.title,
            &item.channel,
            item.duration as f64,
            &lyrics,
            true,
        );
        item.line_sync = crate::lyrics::match_sync(
            &item.title,
            &item.channel,
            item.duration as f64,
            &lyrics,
            false,
        );
    }
    items.sort_by_key(|item| (item.word_sync.is_none(), item.line_sync.is_none()));
    std::thread::scope(|scope| {
        for item in &mut items {
            scope.spawn(move || {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let Ok(file) = tempfile::Builder::new().suffix(".jpg").tempfile() else {
                    return;
                };
                let url = format!("https://i.ytimg.com/vi/{}/mqdefault.jpg", item.id);
                let result = run(
                    Command::new("curl")
                        .args(["-fsS", "--max-time", "4", "--max-filesize", "300000", "-o"])
                        .arg(file.path())
                        .arg(url),
                    cancel,
                    Duration::from_secs(5),
                );
                if result.is_ok() {
                    item.thumbnail = Some(Arc::new(file.into_temp_path()));
                }
            });
        }
    });
    Ok(items)
}

fn youtube_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub fn download(item: &ResultItem, dir: &Path, cancel: &AtomicBool) -> io::Result<Track> {
    if !youtube_id(&item.id) {
        return Err(io::Error::other("ID inválido"));
    }
    let path = dir.join(format!("{}.mp4", item.id));
    if !path.is_file() {
        let template = dir.join(format!("{}.%(ext)s", item.id));
        run(
            downloader()
                .args([
                    "--ignore-config",
                    "--no-playlist",
                    "--continue",
                    "--write-info-json",
                    "--socket-timeout",
                    "10",
                    "-f",
                    "bv[height<=1080][vcodec^=avc1]+ba[ext=m4a]/b[ext=mp4][height<=1080]",
                    "--merge-output-format",
                    "mp4",
                    "-o",
                ])
                .arg(template)
                .args([
                    "--",
                    &format!("https://www.youtube.com/watch?v={}", item.id),
                ]),
            cancel,
            Duration::from_secs(900),
        )?;
    }
    if !path.is_file() || duration(&path, cancel).is_err() {
        return Err(io::Error::other("Vídeo incompleto ou inválido"));
    }
    Ok(Track {
        title: item.title.clone(),
        path,
    })
}

pub fn stem(path: &Path, kind: &str) -> PathBuf {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!("{name}.{kind}.wav"))
}

pub fn prepare(path: &Path, cancel: &AtomicBool) -> io::Result<()> {
    // Only one separation may run at a time, including during cancellation.
    static SEPARATION: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = SEPARATION
        .try_lock()
        .map_err(|_| io::Error::other("Separador ocupado"))?;
    let instrumental = stem(path, "instrumental");
    let vocals = stem(path, "vocals");
    if instrumental.is_file() && vocals.is_file() {
        let expected = duration(path, cancel)?;
        if [&instrumental, &vocals]
            .into_iter()
            .all(|stem| duration(stem, cancel).is_ok_and(|d| (expected - d).abs() < 1.0))
        {
            return Ok(());
        }
    }
    let work = tempfile::tempdir_in(
        path.parent()
            .ok_or_else(|| io::Error::other("Mídia sem pasta"))?,
    )?;
    let input = work.path().join("source.wav");
    run(
        Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-i"])
            .arg(path)
            .args(["-vn", "-ac", "2", "-ar", "44100"])
            .arg(&input),
        cancel,
        Duration::from_secs(180),
    )?;
    let (mut separator, output, accompaniment) =
        if let Some(executable) = std::env::var_os("PALCO_SPLEETER") {
            let mut command = Command::new("nice");
            command.args(["-n", "15"]).arg(executable).args([
                "separate",
                "-p",
                "spleeter:2stems",
                "-o",
            ]);
            (command, work.path().join("source"), "accompaniment.wav")
        } else if cfg!(target_os = "macos") {
            let executable = std::env::var_os("HOME")
                .map(PathBuf::from)
                .map(|home| home.join(".local/bin/demucs"))
                .filter(|path| path.is_file())
                .unwrap_or_else(|| PathBuf::from("demucs"));
            let mut command = Command::new("nice");
            command.args(["-n", "15"]).arg(executable).args([
                "--two-stems",
                "vocals",
                "-n",
                "htdemucs",
                "-d",
                "cpu",
                "-o",
            ]);
            (
                command,
                work.path().join("htdemucs/source"),
                "no_vocals.wav",
            )
        } else {
            let mut command = Command::new("prlimit");
            command.args([
                "--as=6442450944",
                "--",
                "nice",
                "-n",
                "15",
                "spleeter",
                "separate",
                "-p",
                "spleeter:2stems",
                "-o",
            ]);
            (command, work.path().join("source"), "accompaniment.wav")
        };
    run(
        separator
            .arg(work.path())
            .arg(&input)
            .env("CUDA_VISIBLE_DEVICES", "-1")
            .env("OMP_NUM_THREADS", "2")
            .env("TF_NUM_INTRAOP_THREADS", "2")
            .env("TF_NUM_INTEROP_THREADS", "1"),
        cancel,
        Duration::from_secs(1800),
    )?;
    for (file, target) in [("vocals.wav", vocals), (accompaniment, instrumental)] {
        let source = output.join(file);
        let validated = work.path().join(format!("checked-{file}"));
        run(
            Command::new("ffmpeg")
                .args(["-nostdin", "-v", "error", "-xerror", "-i"])
                .arg(source)
                .args(["-af", "volume=-2dB", "-c:a", "pcm_s16le"])
                .arg(&validated),
            cancel,
            Duration::from_secs(180),
        )?;
        if std::fs::metadata(&validated)?.len() <= 100
            || (duration(&input, cancel)? - duration(&validated, cancel)?).abs() >= 1.0
        {
            return Err(io::Error::other("Faixa vazia ou duração incompatível"));
        }
        std::fs::rename(validated, target)?;
    }
    Ok(())
}

pub fn duration(path: &Path, cancel: &AtomicBool) -> io::Result<f64> {
    run(
        Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-show_entries",
                "format=duration",
                "-of",
                "default=noprint_wrappers=1:nokey=1",
            ])
            .arg(path),
        cancel,
        Duration::from_secs(10),
    )?
    .trim()
    .parse()
    .map_err(io::Error::other)
}

/// Evict old downloads and sidecars together. User imports never enter this directory.
pub fn prune(dir: &Path, protected: &[PathBuf], budget: u64) -> io::Result<()> {
    let mut candidates = Vec::new();
    let mut total = 0u64;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        if !meta.is_file() {
            continue;
        }
        let name = entry.file_name();
        let Some((id, _)) = name.to_str().and_then(|n| n.split_once('.')) else {
            continue;
        };
        if !youtube_id(id) {
            continue;
        }
        total = total.saturating_add(meta.len());
        candidates.push((id.to_owned(), entry.path(), meta.len(), meta.modified()?));
    }
    candidates.sort_by_key(|entry| entry.3);
    let mut removed = std::collections::HashSet::new();
    for (id, _, _, _) in &candidates {
        if total <= budget {
            break;
        }
        let media_path = dir.join(format!("{id}.mp4"));
        if protected.contains(&media_path) || !removed.insert(id) {
            continue;
        }
        for (_, path, bytes, _) in candidates.iter().filter(|entry| &entry.0 == id) {
            std::fs::remove_file(path)?;
            total = total.saturating_sub(*bytes);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_preserves_queued_media_and_evicts_sidecars() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let pinned = dir.path().join("abcdefghijk.mp4");
        let evict = dir.path().join("lmnopqrstuv.mp4");
        let sidecar = evict.with_extension("lrc");
        for path in [&pinned, &evict, &sidecar] {
            std::fs::write(path, b"1234")?;
        }
        prune(dir.path(), std::slice::from_ref(&pinned), 4)?;
        assert!(pinned.is_file());
        assert!(!evict.exists());
        assert!(!sidecar.exists());
        Ok(())
    }

    #[test]
    fn cancels_a_running_process() {
        let job = Job::new();
        let token = job.token();
        let start = Instant::now();
        let worker = std::thread::spawn(move || {
            run(
                Command::new("sleep").arg("10"),
                &token,
                Duration::from_secs(12),
            )
        });
        std::thread::sleep(Duration::from_millis(100));
        drop(job);
        assert!(worker.join().unwrap().is_err());
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}

pub fn video_info(path: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path.with_extension("info.json")).ok()?).ok()
}

pub fn recover_video_info(path: &Path, cancel: &AtomicBool) -> Option<Value> {
    if let Some(info) = video_info(path) {
        return Some(info);
    }
    let id = path.file_stem()?.to_str()?;
    if path.parent()?.file_name()? != "cache" || !youtube_id(id) {
        return None;
    }
    let raw = run(
        downloader().args([
            "--ignore-config",
            "--skip-download",
            "--no-playlist",
            "--dump-single-json",
            "--socket-timeout",
            "6",
            "--",
            &format!("https://www.youtube.com/watch?v={id}"),
        ]),
        cancel,
        Duration::from_secs(14),
    )
    .ok()?;
    let value = serde_json::from_str(&raw).ok()?;
    if let Ok(file) = tempfile::NamedTempFile::new_in(path.parent()?) {
        if std::fs::write(file.path(), &raw).is_ok() {
            let _ = file.persist(path.with_extension("info.json"));
        }
    }
    Some(value)
}

pub fn thumbnail(path: &Path, cancel: &AtomicBool) -> io::Result<()> {
    let target = path.with_extension("thumb.jpg");
    if target.is_file() {
        return Ok(());
    }
    let file = tempfile::NamedTempFile::new_in(
        path.parent()
            .ok_or_else(|| io::Error::other("Pasta inválida"))?,
    )?;
    let mut command = Command::new("ffmpeg");
    command
        .args(["-nostdin", "-v", "error", "-y", "-ss", "1", "-i"])
        .arg(path)
        .args([
            "-an",
            "-frames:v",
            "1",
            "-vf",
            "scale=480:-2",
            "-c:v",
            "mjpeg",
            "-f",
            "image2",
            "-update",
            "1",
        ])
        .arg(file.path());
    run(&mut command, cancel, Duration::from_secs(8))?;
    if file.as_file().metadata()?.len() > 0 {
        file.persist(target)?;
    }
    Ok(())
}

pub fn search_key(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .filter_map(|character| {
            Some(match character {
                'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
                'é' | 'è' | 'ê' | 'ë' => 'e',
                'í' | 'ì' | 'î' | 'ï' => 'i',
                'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
                'ú' | 'ù' | 'û' | 'ü' => 'u',
                'ç' => 'c',
                '\u{0300}'..='\u{036f}' => return None,
                character if character.is_alphanumeric() => character,
                _ => ' ',
            })
        })
        .collect()
}

pub fn ui_sound(sound: &str) {
    #[cfg(target_os = "linux")]
    {
        use std::io::Write;
        let settings = crate::audio::settings();
        if settings.effects == 0 { return; }
        let tones: Vec<f32> = match sound {
            "Victory" => vec![523.25,659.25,783.99,1046.5],
            "Pop" => vec![660.0,880.0], "Tink" => vec![784.0], _ => vec![523.25],
        };
        std::thread::spawn(move || {
            let frames = if tones.len()>2 { 1800 } else { 800 };
            let mut pcm=Vec::new();
            for hz in tones {
                for i in 0..frames {
                    let t=i as f32/16000.0;
                    let phase=t*hz*std::f32::consts::TAU;
                    let wave=match settings.style {0=>phase.sin()+0.2*(phase*2.0).sin(),1=>phase.sin(),_=>phase.sin()*0.8+(phase*3.0).sin()*0.2};
                    let envelope=(i as f32/80.0).min(1.0)*(1.0-i as f32/frames as f32).powi(2);
                    let value=(wave*envelope*0.23*settings.effects as f32/100.0*32767.0) as i16;
                    pcm.extend_from_slice(&value.to_le_bytes());
                }
            }
            if let Ok(mut child)=Command::new("paplay").args(["--raw","--rate=16000","--channels=1","--format=s16le","--volume=65536","--stream-name=Efeitos Palco","--client-name=PalcoEfeitos"]).stdin(Stdio::piped()).spawn() {
                if let Some(mut input)=child.stdin.take() { let _=input.write_all(&pcm); }
                let _=child.wait();
            }
        });
    }
    #[cfg(target_os = "macos")]
    {
        let sound=sound.to_owned();
        std::thread::spawn(move || {let _=Command::new("/usr/bin/afplay").args(["-v","0.35",&format!("/System/Library/Sounds/{}.aiff",if sound=="Victory" {"Glass"} else {&sound})]).status();});
    }
}
