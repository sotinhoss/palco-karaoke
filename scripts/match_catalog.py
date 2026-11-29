"""Match the first N catalog rows against YouTube and LRCLIB."""
import argparse
import concurrent.futures
import csv
import json
from http.client import HTTPException
import re
import subprocess
import time
import unicodedata
from pathlib import Path
from urllib.parse import urlencode
from urllib.request import Request, urlopen


def normalize(value):
    decomposed = unicodedata.normalize("NFKD", value.casefold())
    return " ".join(re.findall(r"[^\W_]+", "".join(
        char for char in decomposed if not unicodedata.combining(char)
    )))


def contains(text, phrase):
    return bool(phrase) and f" {phrase} " in f" {text} "


def match(row):
    artist, title = row["Artist"], row["Title"]
    query = f"{artist} {title}"
    result = {"catalog": row, "query": query}
    try:
        url = "https://lrclib.net/api/search?" + urlencode(
            {"artist_name": artist, "track_name": title}
        )
        with urlopen(Request(url, headers={"User-Agent": "KaraokeCatalog/1.0"}), timeout=20) as response:
            lyrics = json.load(response)
        process = subprocess.run(
            ["yt-dlp", "--ignore-config", "--flat-playlist", "--skip-download",
             "--dump-json", "--socket-timeout", "10", f"ytsearch5:{query}"],
            capture_output=True, text=True, timeout=45, check=True,
        )
        videos = [json.loads(line) for line in process.stdout.splitlines()]
    except (OSError, ValueError, HTTPException, subprocess.SubprocessError) as error:
        message = getattr(error, "stderr", None) or str(error)
        if isinstance(message, bytes):
            message = message.decode("utf-8", errors="replace")
        result.update(status="error", error=message.strip())
        return result

    artist_key, title_key = normalize(artist), normalize(title)
    pairs = []
    for video in videos:
        video_title = normalize(video.get("title") or "")
        uploader = normalize(video.get("uploader") or video.get("channel") or "")
        if not contains(video_title, title_key) or not contains(f"{video_title} {uploader}", artist_key):
            continue
        if not video.get("duration") or not video.get("id"):
            continue
        for lyric in lyrics:
            if normalize(lyric.get("artistName") or "") != artist_key:
                continue
            words = bool(lyric.get("hasWordSync") and lyric.get("lyricsfile"))
            if normalize(lyric.get("trackName") or "") != title_key:
                continue
            if not words and not lyric.get("syncedLyrics"):
                continue
            if not lyric.get("duration"):
                continue
            difference = abs(video["duration"] - lyric["duration"])
            if difference <= 2:
                pairs.append((not words, difference, video, lyric))

    if pairs:
        line_only, difference, video, lyric = min(pairs, key=lambda pair: pair[:2])
        result.update(status="matched", duration_difference_seconds=difference,
                      timing="line" if line_only else "word",
                      youtube_url=f"https://www.youtube.com/watch?v={video['id']}",
                      youtube=video, lrclib=lyric)
    else:
        result.update(status="no_match", youtube_results=len(videos), lrclib_results=len(lyrics))
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--catalog", default="mycatalog.csv")
    parser.add_argument("--output", default="mycatalog.json")
    parser.add_argument("--retry-errors", action="store_true")
    parser.add_argument("--limit", type=int, default=100)
    args = parser.parse_args()
    with open(args.catalog, encoding="utf-8-sig", newline="") as source:
        rows = list(csv.DictReader(source, delimiter=";"))[:args.limit]

    output = Path(args.output)
    checkpoint = output.with_suffix(".jsonl")
    results = []
    if checkpoint.exists():
        with checkpoint.open(encoding="utf-8") as saved:
            for line in saved:
                results.append(json.loads(line))
    elif output.exists():
        results = json.loads(output.read_text(encoding="utf-8"))
        with checkpoint.open("x", encoding="utf-8") as saved:
            for result in results:
                saved.write(json.dumps(result, ensure_ascii=False) + "\n")
    if [result["catalog"] for result in results] != rows[:len(results)]:
        raise ValueError("Saved results do not match the requested catalog prefix")

    if args.retry_errors:
        for index, previous in enumerate(results):
            if previous["status"] != "error":
                continue
            result = match(rows[index])
            if result["status"] != "error":
                results[index] = result
            print(f"Retry {index + 1}/{len(rows)} {result['status']}", flush=True)
        repaired = checkpoint.with_suffix(".repair")
        with repaired.open("w", encoding="utf-8") as saved:
            for result in results:
                saved.write(json.dumps(result, ensure_ascii=False) + "\n")
        repaired.replace(checkpoint)

    with checkpoint.open("a", encoding="utf-8", buffering=1) as saved:
        with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
            for start in range(len(results), len(rows), 4):
                batch = rows[start:start + 4]
                for result in pool.map(match, batch):
                    saved.write(json.dumps(result, ensure_ascii=False) + "\n")
                    results.append(result)
                    print(f"{len(results)}/{len(rows)} {result['status']}", flush=True)
                    if result["status"] == "error":
                        time.sleep(2)
    temporary = output.with_suffix(".tmp")
    with temporary.open("w", encoding="utf-8") as destination:
        json.dump(results, destination, ensure_ascii=False, indent=2)
        destination.write("\n")
    temporary.replace(output)


if __name__ == "__main__":
    main()
