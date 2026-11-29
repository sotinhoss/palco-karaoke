"""Prepare Palco WAV stems and pitch references using local Spleeter."""
import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import fcntl
import json
import os
from pathlib import Path
import subprocess
import shutil
import sys
import tempfile
from time import monotonic, sleep

from download_br_library import ROOT as MAC_LIBRARY

SCRIPTS = Path(__file__).resolve().parent
DATA = SCRIPTS.parent / ".palco-mac"
ENV = dict(os.environ,
           CUDA_VISIBLE_DEVICES="-1", OMP_NUM_THREADS="2",
           TF_NUM_INTRAOP_THREADS="2", TF_NUM_INTEROP_THREADS="1")
if sys.platform == "darwin":
    ENV.setdefault("MODEL_PATH", str(DATA / "spleeter-models"))
SPLEETER = os.environ.get("PALCO_SPLEETER", str(DATA / "spleeter-env/bin/spleeter")
                         if sys.platform == "darwin" else "spleeter")
FFMPEG = ["ffmpeg", "-nostdin", "-v", "error"]


def run(command, **kwargs):
    return subprocess.run(command, check=True, timeout=1800, **kwargs)


def duration(path):
    return float(run(
        ["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(path)],
        capture_output=True, text=True,
    ).stdout)


def publish(files, output):
    # Stage on the destination filesystem so the final renames remain atomic.
    with tempfile.TemporaryDirectory(prefix=".palco-publish-", dir=output) as folder:
        staged = []
        for source, target in files:
            if source.parent.stat().st_dev == output.stat().st_dev:
                staged.append((source, target))
                continue
            temporary = Path(folder) / target.name
            shutil.copyfile(source, temporary)
            staged.append((temporary, target))
        for source, target in staged:
            source.replace(target)


def prepare(video, binary, output):
    stem = output / video.stem
    vocal = Path(f"{stem}.vocals.wav")
    instrumental = Path(f"{stem}.instrumental.wav")
    reference = vocal.with_suffix(".pitch-v2")
    expected = duration(video)
    try:
        ready = all(path.stat().st_size > 100 and abs(duration(path) - expected) < 1
                    for path in (vocal, instrumental))
    except (FileNotFoundError, ValueError, subprocess.CalledProcessError):
        ready = False
    if ready and reference.is_file():
        return False
    with tempfile.TemporaryDirectory(prefix=".palco-stems-", dir=os.environ.get("PALCO_STEMS_TMPDIR", output)) as folder:
        work = Path(folder)
        if not ready:
            source = work / "source.wav"
            run([*FFMPEG, "-i", str(video), "-vn", "-ac", "2", "-ar", "44100", str(source)])
            run([SPLEETER, "separate", "-p", "spleeter:2stems",
                 "-o", folder, str(source)], env=ENV, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
            for name in ("vocals", "accompaniment"):
                checked = work / f"{name}.wav"
                run([*FFMPEG, "-xerror", "-i", str(work / "source" / checked.name),
                     "-af", "volume=-2dB", "-c:a", "pcm_s16le", str(checked)])
                if checked.stat().st_size <= 100 or abs(duration(checked) - duration(source)) >= 1:
                    raise ValueError(f"Faixa inválida: {name}")
        voice = vocal if ready else work / "vocals.wav"
        pcm = work / "pitch.pcm"
        run([*FFMPEG, "-i", str(voice), "-ac", "1", "-ar", "16000", "-f", "s16le", str(pcm)])
        pitch = work / "reference.pitch-v2"
        with pcm.open("rb") as source, pitch.open("wb") as target:
            run([str(binary)], stdin=source, stdout=target)
        files = [] if ready else [
            (work / "vocals.wav", vocal), (work / "accompaniment.wav", instrumental),
        ]
        publish([*files, (pitch, reference)], output)
    return True


def ready_videos(library, videos):
    with os.scandir(library) as entries:
        sizes = {
            entry.name: entry.stat().st_size for entry in entries
            if entry.name.endswith((".instrumental.wav", ".vocals.wav", ".vocals.pitch-v2"))
            and not entry.name.startswith("._") and entry.is_file()
        }
    return {
        video for video in videos
        if sizes.get(video.stem + ".instrumental.wav", 0) > 100
        and sizes.get(video.stem + ".vocals.wav", 0) > 100
        and video.stem + ".vocals.pitch-v2" in sizes
    }


def library_available(library):
    try:
        return library.parent.is_mount() and (library / "br-mycatalog.json").is_file()
    except OSError:
        return False


def prepare_with_resume(video, binary, library, wait):
    while True:
        while wait and not library_available(library):
            sleep(3)
        try:
            return prepare(video, binary, library)
        except (OSError, ValueError, subprocess.SubprocessError):
            if not wait or library_available(library):
                raise
            print("Aguardando o volume da biblioteca para retomar a faixa", flush=True)


def main():
    parser = argparse.ArgumentParser()
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--benchmark", action="store_true")
    mode.add_argument("--jobs", type=int, choices=range(1, 9))
    parser.add_argument("--library", type=Path, default=MAC_LIBRARY)
    parser.add_argument("--exclude", type=Path)
    parser.add_argument("--wait-for-volume", action="store_true")
    args = parser.parse_args()
    library = args.library.resolve()
    if not (library.is_dir() and (library / "br-mycatalog.json").is_file()):
        raise SystemExit(f"Biblioteca indisponível: {library}")
    videos = sorted(p for p in library.glob("*.mp4") if not p.name.startswith("._"))
    if args.exclude:
        excluded = set(json.loads(args.exclude.read_text()))
        videos = [video for video in videos if video.name not in excluded]
    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder)
        binary = work / "palco-pitch"
        run(["cc", "-O3", "-ffp-contract=off", str(SCRIPTS / "palco-pitch.c"), "-lm", "-o", str(binary)])
        if args.benchmark:
            clips = []
            for index in range(6):
                video = videos[index * len(videos) // 6]
                clip = work / f"{index}.wav"
                run([*FFMPEG, "-i", str(video), "-t", "45", "-vn", "-ac", "2", "-ar", "44100", str(clip)])
                clips.append(clip)
            for jobs in (1, 2, 3, 6):
                with tempfile.TemporaryDirectory(dir=work) as output:
                    start = monotonic()
                    with ThreadPoolExecutor(jobs) as pool:
                        list(pool.map(lambda clip: prepare(clip, binary, Path(output)), clips))
                    print(f"{jobs} instâncias: {monotonic() - start:.2f} s", flush=True)
            return
        with (library / ".palco-stems.lock").open("a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            print(f"{len(videos)} vídeos · {args.jobs} instâncias", flush=True)
            ready = ready_videos(library, videos)
            print(f"Prontos: {len(ready)}/{len(videos)}", flush=True)
            failures = 0
            with ThreadPoolExecutor(args.jobs) as pool:
                tasks = {
                    pool.submit(prepare_with_resume, video, binary, library, args.wait_for_volume): video
                    for video in videos if video not in ready
                }
                try:
                    for index, task in enumerate(as_completed(tasks), len(ready) + 1):
                        video = tasks[task]
                        try:
                            status = "salvo" if task.result() else "já pronto"
                        except (ValueError, OSError, subprocess.SubprocessError) as error:
                            failures += 1
                            detail = getattr(error, "stderr", None)
                            if isinstance(detail, bytes):
                                detail = detail.decode(errors="replace")
                            status = f"erro: {detail or error}"
                        print(f"[{index}/{len(videos)}] {status} · {video.name}", flush=True)
                except KeyboardInterrupt:
                    pool.shutdown(wait=True, cancel_futures=True)
                    raise SystemExit("Interrompido. Rode novamente para retomar.")
            if failures:
                raise SystemExit(f"{failures} vídeos com erro")


if __name__ == "__main__":
    main()
