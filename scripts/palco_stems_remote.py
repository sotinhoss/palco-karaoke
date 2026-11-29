"""Transfer only the audio and generated files for the Mac's assigned videos."""
import json
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile

from palco_stems_panel import MAC_LOG, MAC_QUEUE, library
from prepare_br_library import duration, publish

SUFFIXES = (".instrumental.wav", ".vocals.wav", ".vocals.pitch-v2")


def main():
    action, *arguments = sys.argv[1:]
    root = library()
    if root is None:
        print("Volume da biblioteca indisponível", file=sys.stderr)
        raise SystemExit(75)
    if action == "plan":
        if MAC_QUEUE.exists():
            raise SystemExit("O Mac já tem uma fila atribuída")
        pending = [
            video for video in sorted(root.glob("*.mp4"))
            if not video.name.startswith("._") and not all(
                (root / (video.stem + suffix)).is_file() for suffix in SUFFIXES
            )
        ]
        count = round(len(pending) * 0.65)
        temporary = MAC_QUEUE.with_suffix(".tmp")
        temporary.write_text(json.dumps([p.name for p in pending[-count:]] if count else []))
        temporary.replace(MAC_QUEUE)
        print(f"Mac: {count}; Linux: {len(pending)-count} pendentes")
        return
    queue = json.loads(MAC_QUEUE.read_text())
    if action == "list":
        print(json.dumps(queue))
        return
    if action == "error":
        with MAC_LOG.open("a") as log:
            print(f"erro · {queue[int(arguments[0])]}", file=log)
        return
    video = root / queue[int(arguments[0])]
    targets = [root / (video.stem + suffix) for suffix in SUFFIXES]
    if action == "fetch":
        if all(path.is_file() for path in targets):
            return
        subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-i", str(video),
                        "-vn", "-ac", "2", "-ar", "44100", "-f", "flac", "pipe:1"], check=True)
        return
    if action != "save":
        raise SystemExit("Operação desconhecida")
    scratch = MAC_QUEUE.parent / "temporarios"
    scratch.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".palco-mac-transfer-", dir=scratch) as folder:
        work = Path(folder)
        names = ("instrumental.flac", "vocals.flac", "reference.pitch-v2")
        with tarfile.open(fileobj=sys.stdin.buffer, mode="r|") as archive:
            for name in names:
                member = archive.next()
                if member is None or member.name != name or not member.isfile():
                    raise ValueError("Pacote de faixas incompleto")
                with archive.extractfile(member) as source, (work / name).open("wb") as target:
                    while chunk := source.read(1024 * 1024):
                        target.write(chunk)
        expected = duration(video)
        for name in ("instrumental", "vocals"):
            wav = work / (name + ".wav")
            subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-xerror", "-i",
                            str(work / (name + ".flac")), "-c:a", "pcm_s16le", str(wav)], check=True)
            if abs(duration(wav) - expected) >= 1:
                raise ValueError("Duração incompatível")
        publish([(work / name, target) for name, target in
                 zip(("instrumental.wav", "vocals.wav", names[-1]), targets)], root)
    with MAC_LOG.open("a") as log:
        print(f"salvo · {video.name}", file=log)


if __name__ == "__main__":
    try:
        main()
    except (OSError, subprocess.CalledProcessError):
        if library() is None:
            raise SystemExit(75)
        raise
