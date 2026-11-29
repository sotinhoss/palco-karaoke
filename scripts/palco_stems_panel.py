"""Local monitor and launcher for the library preparation batch."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

HERE = Path(__file__).resolve().parent
RUNTIME = Path.home() / ".local/share/palco/runtime"
LOG = HERE / "preparacao.log"
MAC_LOG = HERE / "mac.log"
MAC_QUEUE = HERE / "mac-queue.json"
STATE = {"message": "Aguardando a montagem da biblioteca", "done": 0, "total": 0, "errors": 0}
PROGRESS = re.compile(r"^\[(\d+)/(\d+)\] ")

PAGE = r"""<!doctype html><html lang="pt-BR"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Preparação da biblioteca · Palco</title>
<style>
body{margin:0;background:#171428;color:#f4efff;font:18px system-ui,sans-serif}
main{max-width:780px;margin:8vh auto;padding:24px}
h1{font-size:clamp(2rem,6vw,3.6rem);margin:0 0 24px}
section{background:#252039;border:1px solid #3d3455;border-radius:18px;padding:24px}
progress{width:100%;height:24px;accent-color:#bf9bff}
strong{font-size:2rem} pre{white-space:pre-wrap;color:#ddd1f1;max-height:45vh;overflow:auto}
</style>
<main><h1>Preparação da biblioteca</h1><section>
<p id="state" role="status">Carregando…</p>
<strong id="count"></strong><progress id="bar" value="0" max="1"></progress>
<p id="errors"></p><pre id="recent"></pre>
</section></main><script>
const el = id => document.getElementById(id);
async function refresh() {
  try {
    const s = await (await fetch('/status', {cache:'no-store'})).json();
    el('state').textContent = s.message;
    el('count').textContent = s.total ? s.done + ' / ' + s.total : '';
    el('bar').max = s.total || 1;
    el('bar').value = s.done;
    el('errors').textContent = s.total ? s.errors + ' vídeos com erro' : '';
    el('recent').textContent = s.recent.join('\n');
  } catch {
    el('state').textContent = 'Conexão com o painel interrompida';
  } finally {
    setTimeout(refresh, 2000);
  }
}
refresh();
</script></html>"""


def library():
    # Accessing the path triggers systemd's automount after a reconnect.
    mount_point = Path(os.environ.get("PALCO_MOUNT_POINT", "/media/palco-library"))
    try:
        if mount_point.is_mount():
            (mount_point / "Palco-Library").is_dir()
    except OSError:
        pass
    volume_uuid = os.environ.get("PALCO_VOLUME_UUID")
    if not volume_uuid:
        path = mount_point / "Palco-Library"
        return path if (path / "br-mycatalog.json").is_file() and os.access(path, os.W_OK) else None
    result = subprocess.run(
        ["findmnt", "--json", "--output", "TARGET", "--source", f"UUID={volume_uuid}"],
        capture_output=True, text=True,
    )
    if result.returncode:
        return None
    for mount in json.loads(result.stdout).get("filesystems", []):
        path = Path(mount["target"]) / "Palco-Library"
        try:
            if (path / "br-mycatalog.json").is_file() and os.access(path, os.W_OK):
                return path
        except OSError:
            continue
    return None


def process_library():
    while (path := library()) is None:
        time.sleep(3)
    STATE["message"] = "Processando com duas instâncias do Spleeter"
    scratch = HERE / "temporarios"
    scratch.mkdir(exist_ok=True)
    environment = dict(os.environ, PALCO_STEMS_TMPDIR=str(scratch), PALCO_SPLEETER=str(RUNTIME / "spleeter/bin/spleeter"),
                       MODEL_PATH=str(RUNTIME / "models"))
    command = [sys.executable, "-u", str(HERE / "prepare_br_library.py"),
               "--jobs", "2", "--library", str(path), "--wait-for-volume"]
    if MAC_QUEUE.exists():
        command.extend(["--exclude", str(MAC_QUEUE)])
        STATE["message"] = "Processamento distribuído entre Linux e Mac"
    with LOG.open("w", encoding="utf-8", buffering=1) as log:
        with subprocess.Popen(command, env=environment, stdout=subprocess.PIPE,
                              stderr=subprocess.STDOUT, text=True) as process:
            for line in process.stdout:
                log.write(line)
                if line.startswith("Prontos: "):
                    STATE["done"], STATE["total"] = map(int, line.removeprefix("Prontos: ").split("/"))
                match = PROGRESS.match(line)
                if match:
                    STATE["done"], STATE["total"] = map(int, match.groups())
                    STATE["errors"] += "] erro:" in line
            code = process.wait()
    STATE["message"] = "Processamento concluído" if code == 0 else "Processamento encerrado com erros"


class Panel(BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/":
            self.respond(PAGE.encode(), "text/html; charset=utf-8")
        elif self.path == "/status":
            recent = LOG.read_text(errors="replace").splitlines()[-9:] if LOG.exists() else []
            state = {**STATE, "recent": recent}
            if STATE["message"].startswith("Processa") and not library():
                state["message"] = "Aguardando a montagem da biblioteca"
            if MAC_QUEUE.exists():
                mac = MAC_LOG.read_text(errors="replace").splitlines() if MAC_LOG.exists() else []
                total = len(json.loads(MAC_QUEUE.read_text()))
                mac_errors = sum(line.startswith("erro · ") for line in mac)
                mac_done = len({line for line in mac if line.startswith("salvo · ")})
                state["done"] += mac_done
                state["total"] += total
                state["errors"] += mac_errors
                state["recent"] = ["Linux", *recent[-5:], "", "Mac", *mac[-5:]]
                if mac_done < total and state["message"] == "Processamento concluído":
                    state["message"] = "Fila do Linux concluída · aguardando o Mac"
            self.respond(json.dumps(state).encode(), "application/json")
        else:
            self.send_error(404)

    def respond(self, body, content_type):
        self.send_response(200)
        self.send_header("Content-Type", content_type)
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_args):
        pass


if __name__ == "__main__":
    with ThreadingHTTPServer(("127.0.0.1", 8769), Panel) as server:
        threading.Thread(target=process_library, daemon=True).start()
        server.serve_forever()
