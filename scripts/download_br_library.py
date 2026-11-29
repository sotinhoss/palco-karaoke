"""Download the Portuguese catalog into a flat, offline Palco library."""
import argparse
import concurrent.futures
import fcntl
import json
import os
import unicodedata
from pathlib import Path
import re
import shutil
import subprocess

MAX_HEIGHT = 720
VIDEO_FORMAT = (
    f"bv*[height<={MAX_HEIGHT}][vcodec^=avc1]+ba[ext=m4a]/"
    f"b[height<={MAX_HEIGHT}][ext=mp4]"
)

ROOT = Path(os.environ.get("PALCO_LIBRARY", str(
    Path(os.environ.get("XDG_DATA_HOME", str(Path.home() / ".local/share"))) / "palco/musicas"
))).expanduser()
CATALOG = Path(os.environ.get("PALCO_CATALOG", str(
    Path(__file__).resolve().parents[1] / "br-mycatalog.json"
))).expanduser()


def track_paths(item):
    video_id, row = item
    song = row["catalog"]
    title = f"{song['Artist']} - {song['Title']}"
    stem = re.sub(r'[<>:"/\\|?*\x00-\x1f]', "_", title).strip()[:55]
    base = ROOT / f"{stem} [{video_id}]"
    video = Path(f"{base}.mp4")
    lyrics = Path(f"{base}.lyricsfile.yaml")
    source = row["lrclib"]
    if not source.get("lyricsfile"):
        lyrics = Path(f"{base}.lrc")
    return title, video, lyrics


def download(item, paths):
    video_id, row = item
    title, video, lyrics = paths
    source = row["lrclib"]
    if shutil.disk_usage(ROOT).free < 5 * 1024**3:
        raise RuntimeError("Menos de 5 GiB livres no volume")
    if not video.is_file() or not video.stat().st_size:
        stage = ROOT / ".downloads" / video_id
        command = [
            "yt-dlp", "--ignore-config", "--no-playlist", "--continue",
            "--retries", "3", "--fragment-retries", "3", "--socket-timeout", "20",
            "--newline", "--progress", "--progress-delta", "5",
            "-f", VIDEO_FORMAT,
            "--merge-output-format", "mp4", "-o", f"{stage}.%(ext)s",
            row["youtube_url"],
        ]
        downloaded = Path(f"{stage}.mp4")
        probe = None
        if downloaded.is_file():
            probe = subprocess.run(
                ["ffprobe", "-v", "error", "-show_entries", "stream=codec_type",
                 "-of", "csv=p=0", str(downloaded)], capture_output=True, text=True,
            )
        if probe is None or probe.returncode or not {"audio", "video"} <= set(probe.stdout.splitlines()):
            log_path = ROOT / ".downloads" / f"{video_id}.log"
            with log_path.open("a") as log:
                offset = log.tell()
                failed = subprocess.run(command, stdout=log, stderr=subprocess.STDOUT).returncode
            if failed:
                with log_path.open("rb") as log:
                    log.seek(offset)
                    errors = log.read().lower()
                if b"confirm your age" in errors:
                    return "restrição de idade", title
                if b"confirm you" in errors:
                    return "YouTube exige login", title
                if b"video unavailable" in errors:
                    return "vídeo indisponível", title
                return "erro", title
        if not downloaded.is_file() or not downloaded.stat().st_size:
            return "erro", title
        downloaded.replace(video)
    temporary = lyrics.with_suffix(".tmp")
    temporary.write_text(source.get("lyricsfile") or source["syncedLyrics"], encoding="utf-8")
    temporary.replace(lyrics)
    return "salvo", title


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--status", action="store_true")
    args = parser.parse_args()
    if not ROOT.is_dir():
        raise SystemExit(f"Biblioteca indisponível: {ROOT}")
    rows = json.loads(CATALOG.read_text(encoding="utf-8"))
    unique = {}
    for row in rows:
        video_id = row["youtube"]["id"]
        if video_id not in unique or row["timing"] == "word" and unique[video_id]["timing"] != "word":
            unique[video_id] = row
    if args.status:
        pending_tracks(unique)
        return
    (ROOT / ".downloads").mkdir(exist_ok=True)
    with (ROOT / ".downloads" / "lock").open("a") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise SystemExit("Já existe uma fila ativa.")
        if not (ROOT / CATALOG.name).exists():
            shutil.copyfile(CATALOG, ROOT / CATALOG.name)
        pending = pending_tracks(unique)
        run_queue(pending)


def pending_tracks(unique):
    with os.scandir(ROOT) as entries:
        files = {
            unicodedata.normalize("NFC", entry.name): Path(entry.path)
            for entry in entries
            if entry.name.endswith((".mp4", ".lrc", ".lyricsfile.yaml"))
            and not entry.name.startswith("._")
            and entry.is_file() and entry.stat().st_size
        }
    pending = []
    for item in unique.items():
        title, video, lyrics = track_paths(item)
        existing_video = files.get(unicodedata.normalize("NFC", video.name))
        existing_lyrics = files.get(unicodedata.normalize("NFC", lyrics.name))
        if existing_video is None or existing_lyrics is None:
            pending.append((item, (title, existing_video or video, lyrics)))
    print(f"Palco Library · {len(unique) - len(pending)}/{len(unique)} prontos · "
          f"{len(pending)} pendentes · novos downloads até {MAX_HEIGHT}p", flush=True)
    return pending


def run_queue(pending):
    remaining = iter(pending)
    failures = completed = 0
    with concurrent.futures.ThreadPoolExecutor(max_workers=3) as pool:
        active = {pool.submit(download, *task) for task in pending[:3]}
        for _ in active:
            next(remaining)
        while active:
            done, active = concurrent.futures.wait(
                active, return_when=concurrent.futures.FIRST_COMPLETED,
            )
            for future in done:
                status, title = future.result()
                completed += 1
                print(f"[{completed}/{len(pending)} pendentes] {status} · {title}", flush=True)
                failures += status != "salvo"
            for _ in done:
                task = next(remaining, None)
                if task is not None:
                    active.add(pool.submit(download, *task))
    print(f"Fim da fila · {failures} erros nesta execução", flush=True)


if __name__ == "__main__":
    main()
