#!/usr/bin/env python3
"""Copy a library across two internal volumes, preserving and verifying originals."""
import argparse, concurrent.futures, hashlib, json, os, shutil, threading, time
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument('source', type=Path)
parser.add_argument('library', type=Path)
parser.add_argument('spill', type=Path)
parser.add_argument('state', type=Path)
args = parser.parse_args()
source, library, spill, state = map(lambda p: p.resolve(), (args.source, args.library, args.spill, args.state))
for path in (library, spill, state): path.mkdir(parents=True, exist_ok=True)
if os.stat(library).st_dev == os.stat(spill).st_dev:
    raise SystemExit('Os destinos precisam estar em discos diferentes.')
lock = threading.Lock()
started = time.time()

def write_json(path, data):
    temp = path.with_suffix('.tmp')
    temp.write_text(json.dumps(data, ensure_ascii=False))
    os.replace(temp, path)

def digest(path):
    h = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(4 * 1024 * 1024), b''): h.update(block)
    return h.hexdigest()

plan_path = state / 'plan.json'
if plan_path.exists():
    saved = json.loads(plan_path.read_text())
    if saved['source'] != str(source) or saved['library'] != str(library) or saved['spill'] != str(spill):
        raise SystemExit('O plano existente pertence a outra origem ou destino.')
    plan = saved['files']
else:
    files = []
    for base, dirs, names in os.walk(source):
        dirs[:] = [d for d in dirs if not d.startswith('.')]
        for name in names:
            if name.startswith('.') or name.endswith('.lock'): continue
            path = Path(base) / name
            if path.is_symlink() or not path.is_file(): continue
            files.append((path, path.stat().st_size))
    files.sort(key=lambda item: (item[0].suffix.lower() == '.wav', str(item[0])))
    free = [shutil.disk_usage(p).free for p in (library, spill)]
    plan = []
    for path, size in files:
        rel = str(path.relative_to(source))
        disk = int(free[1] > free[0]) if path.suffix.lower() == '.wav' else 0
        if free[disk] - size < 40 * 1024**3:
            raise SystemExit('O plano não mantém 40 GiB livres em cada disco.')
        free[disk] -= size
        plan.append({'relative': rel, 'size': size, 'disk': disk})
    write_json(plan_path, {'source': str(source), 'library': str(library), 'spill': str(spill), 'files': plan, 'remaining': free})

receipts_path = state / 'verified.jsonl'
receipts = {}
if receipts_path.exists():
    for line in receipts_path.read_text().splitlines():
        try:
            item = json.loads(line); receipts[item['relative']] = item
        except (ValueError, KeyError): pass
progress = {'total_files': len(plan), 'total_bytes': sum(p['size'] for p in plan), 'verified_files': 0, 'verified_bytes': 0, 'errors': [], 'conflicts': [], 'status': 'copying', 'started': started}

def copy(entry):
    rel, size = entry['relative'], entry['size']
    src = source / rel
    dest = (spill if entry['disk'] else library) / rel
    logical = library / rel
    previous = receipts.get(rel)
    if previous and Path(previous['destination']).exists():
        old = Path(previous['destination']).stat()
        if old.st_size == size and old.st_mtime_ns == previous['mtime_ns']:
            return previous
    dest.parent.mkdir(parents=True, exist_ok=True)
    src_hash = None
    conflict = False
    if dest.exists():
        src_hash = digest(src)
        if dest.stat().st_size != size or digest(dest) != src_hash:
            conflict = True
            dest = (spill if entry['disk'] else state) / 'conflicts' / rel
            dest.parent.mkdir(parents=True, exist_ok=True)
    if not dest.exists():
        temp = dest.with_name(dest.name + '.palco-copy-part')
        h = hashlib.sha256()
        with src.open('rb') as reader, temp.open('wb') as writer:
            while True:
                block = reader.read(4 * 1024 * 1024)
                if not block: break
                h.update(block); writer.write(block)
            writer.flush(); os.fsync(writer.fileno())
        src_hash = h.hexdigest()
        if temp.stat().st_size != size or digest(temp) != src_hash:
            raise IOError('Checksum diferente: ' + rel)
        shutil.copystat(src, temp)
        # Never replace an existing original.
        os.link(temp, dest); temp.unlink()
    if src_hash is None: src_hash = digest(src)
    if entry['disk'] and not conflict:
        logical.parent.mkdir(parents=True, exist_ok=True)
        if not os.path.lexists(logical): logical.symlink_to(dest)
        elif logical.resolve() != dest.resolve():
            if logical.stat().st_size != size or digest(logical) != src_hash:
                conflict = True
    return {'relative': rel, 'destination': str(dest), 'size': size, 'sha256': src_hash, 'mtime_ns': dest.stat().st_mtime_ns, 'conflict': conflict}

with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
    tasks = {pool.submit(copy, item): item for item in plan}
    for future in concurrent.futures.as_completed(tasks):
        entry = tasks[future]
        try:
            result = future.result()
            with receipts_path.open('a') as stream:
                stream.write(json.dumps(result, ensure_ascii=False) + '\n'); stream.flush()
            progress['verified_files'] += 1
            progress['verified_bytes'] += entry['size']
            if result.get('conflict'): progress['conflicts'].append(entry['relative'])
        except Exception as error:
            progress['errors'].append({'file': entry['relative'], 'error': str(error)})
        progress['updated'] = time.time()
        write_json(state / 'progress.json', progress)
progress['status'] = 'complete' if not progress['errors'] else 'needs_retry'
progress['elapsed'] = time.time() - started
write_json(state / 'progress.json', progress)
print(json.dumps(progress, ensure_ascii=False), flush=True)
raise SystemExit(bool(progress['errors']))
