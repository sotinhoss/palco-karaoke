"""Process the Mac's share of the Palco batch and return lossless stems."""
from concurrent.futures import ThreadPoolExecutor, as_completed
import fcntl
import json
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile
from time import sleep

from prepare_br_library import FFMPEG, SCRIPTS, prepare, run

REMOTE = ["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10",
          os.environ.get("PALCO_SSH_HOST", "palco-linux"),
          "python3 .local/share/palco/preparacao/palco_stems_remote.py"]


def remote_run(action, *args, **kwargs):
    while True:
        for stream in (kwargs.get("stdin"), kwargs.get("stdout")):
            if hasattr(stream, "seek"):
                stream.seek(0)
        target = kwargs.get("stdout")
        if hasattr(target, "truncate"):
            target.truncate()
        try:
            return run([*REMOTE, action, *args], **kwargs)
        except subprocess.CalledProcessError as error:
            if error.returncode not in (75, 255):
                raise
            print("Aguardando o volume da biblioteca ou a conexão com o Palco", flush=True)
            sleep(15)


def process(index, binary):
    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder)
        audio = work / "source.flac"
        with audio.open("wb") as target:
            remote_run("fetch", str(index), stdout=target)
        if audio.stat().st_size == 0:
            return "já pronto"
        decoded = work / "source.wav"
        run([*FFMPEG, "-i", str(audio), "-c:a", "pcm_s16le", str(decoded)])
        prepare(decoded, binary, work)
        for name in ("instrumental", "vocals"):
            run([*FFMPEG, "-i", str(work / f"source.{name}.wav"),
                 str(work / f"{name}.flac")])
        package = work / "stems.tar"
        with tarfile.open(package, "w") as archive:
            archive.add(work / "instrumental.flac", arcname="instrumental.flac")
            archive.add(work / "vocals.flac", arcname="vocals.flac")
            archive.add(work / "source.vocals.pitch-v2", arcname="reference.pitch-v2")
        with package.open("rb") as source:
            remote_run("save", str(index), stdin=source)
        return "salvo"


def main():
    with (SCRIPTS.parent / ".palco-mac-worker.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        names = json.loads(remote_run("list", capture_output=True).stdout)
        with tempfile.TemporaryDirectory() as folder:
            binary = Path(folder) / "palco-pitch"
            run(["cc", "-O3", "-ffp-contract=off", str(SCRIPTS / "palco-pitch.c"),
                 "-lm", "-o", str(binary)])
            print(f"Mac · {len(names)} vídeos · seis instâncias", flush=True)
            with ThreadPoolExecutor(6) as pool:
                tasks = {pool.submit(process, index, binary): index for index in range(len(names))}
                try:
                    for count, task in enumerate(as_completed(tasks), 1):
                        index = tasks[task]
                        try:
                            status = task.result()
                        except (OSError, ValueError, subprocess.SubprocessError) as error:
                            status = f"erro ({error})"
                            try:
                                subprocess.run([*REMOTE, "error", str(index)], timeout=15, check=False)
                            except (OSError, subprocess.SubprocessError):
                                pass
                        print(f"[{count}/{len(names)}] {status} · {names[index]}", flush=True)
                except KeyboardInterrupt:
                    pool.shutdown(wait=True, cancel_futures=True)
                    raise


if __name__ == "__main__":
    main()
