#!/usr/bin/env python3
"""Mockup fidelity gate: score app captures against design artboards (pixel + block SSIM).

Each pair of the config is one (screen, variant) ↔ artboard PNG. A pair passes when, on its
unmasked area, at least `pixel_min` % of pixels differ by at most `tolerance`/255 on every channel
AND the mean grey SSIM over `block` px blocks is at least `ssim_min`. A capture is stale (FAIL)
when the sources under `hash_paths` changed after it was taken. Captures come from capture.js
(omp eval `browser`); this script only reads files, so it runs from any shell or verify command.

Writes <evidence>/diff/<id>.png (heatmap) and <evidence>/REPORT.md; exit 1 when a selected pair
fails. Needs Python 3 with Pillow and numpy.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
import tempfile
from functools import lru_cache
from pathlib import Path

import numpy as np
from PIL import Image

DEFAULTS = {'pixel_min': 98.0, 'tolerance': 16, 'ssim_min': 0.95, 'block': 16}
BLOCK_MASKED_MAX = 0.5  # a block more than half masked is skipped by SSIM


# ---------------------------------------------------------------- config


class Config:
    def __init__(self, path: Path):
        raw = json.loads(path.read_text())
        top = subprocess.run(['git', 'rev-parse', '--show-toplevel'], cwd=path.parent, capture_output=True, text=True)
        self.root = Path(top.stdout.strip()) if top.returncode == 0 else path.parent
        self.path = path
        self.title = raw.get('title', 'Mockup fidelity')
        self.evidence = self.root / raw.get('evidence', 'evidence/fidelity')
        self.hash_paths = list(raw.get('hash_paths') or [])
        if not self.hash_paths:
            raise SystemExit(f'{path}: "hash_paths" must list the UI source dirs (a capture older than them is stale)')
        t = {**DEFAULTS, **raw.get('thresholds', {})}
        self.pixel_min, self.tolerance = float(t['pixel_min']), int(t['tolerance'])
        self.ssim_min, self.block = float(t['ssim_min']), int(t['block'])
        self.frame = raw.get('frame') or {'mode': 'full'}
        self.pairs = raw['pairs']
        ids = [p['id'] for p in self.pairs]
        dup = {i for i in ids if ids.count(i) > 1}
        if dup:
            raise SystemExit(f'{path}: duplicate pair ids: {", ".join(sorted(dup))}')


def load_rgb(path: Path) -> np.ndarray:
    with Image.open(path) as im:
        return np.asarray(im.convert('RGB'))


# ---------------------------------------------------------------- artboard frame


def desk_pixels(a: np.ndarray) -> np.ndarray:
    """Pixels of a blue-grey desktop wallpaper (light or dark) around a mockup window."""
    a = a.astype(np.int16)
    r, g, b = a[..., 0], a[..., 1], a[..., 2]
    return (b - r >= 6) & (b >= g) & (a.max(-1) < 150)


def longest_run(flags: np.ndarray, gap: int) -> tuple[int, int]:
    """First and last index of the longest run of True, bridging holes of up to `gap` False."""
    idx = np.flatnonzero(flags)
    if idx.size == 0:
        return 0, -1
    breaks = np.flatnonzero(np.diff(idx) > gap + 1)
    starts = np.concatenate(([idx[0]], idx[breaks + 1]))
    ends = np.concatenate((idx[breaks], [idx[-1]]))
    best = int(np.argmax(ends - starts))
    return int(starts[best]), int(ends[best])


def find_frame(a: np.ndarray, frame: dict) -> tuple[int, int, int, int]:
    """(x, y, w, h) of the app window on an artboard.

    mode "full": the whole artboard. mode "desk": a window drawn on a desktop wallpaper under a
    menu bar of `menu_bar` px (macOS-style design canvases); the whole image when no desk shows."""
    h, w = a.shape[:2]
    if frame.get('mode', 'full') == 'full':
        return 0, 0, w, h
    if frame['mode'] != 'desk':
        raise SystemExit(f'unknown frame mode {frame["mode"]!r} (full | desk)')
    menu_bar = int(frame.get('menu_bar', 26))
    desk = desk_pixels(a)
    if desk[:, 0].mean() < 0.5:
        return 0, 0, w, h
    window = ~desk
    window[:menu_bar] = False
    y0, y1 = menu_bar, h - 1
    # Rows bridge thin bluish bands inside the window (a focused field); columns stop at the
    # desk strip left of a page scrollbar.
    for share in (0.2, 0.5):
        x0, x1 = longest_run(window[y0:y1 + 1].mean(0) > share, 4)
        y0, y1 = longest_run(window[:, x0:x1 + 1].mean(1) > share, 16)
    return x0, y0, x1 - x0 + 1, y1 - y0 + 1


@lru_cache(maxsize=None)
def _artboard(path: str, frame_json: str) -> tuple[np.ndarray, tuple[int, int, int, int]]:
    a = load_rgb(Path(path))
    x, y, w, h = find_frame(a, json.loads(frame_json))
    return a[y:y + h, x:x + w], (x, y, w, h)


def artboard_window(cfg: Config, pair: dict) -> tuple[np.ndarray, tuple[int, int, int, int]]:
    return _artboard(str(cfg.root / pair['artboard']), json.dumps(pair.get('frame', cfg.frame), sort_keys=True))


# ---------------------------------------------------------------- scoring


def mask_array(w: int, h: int, masks: list[dict]) -> np.ndarray:
    covered = np.zeros((h, w), bool)
    for m in masks:
        covered[max(m['y'], 0):m['y'] + m['h'], max(m['x'], 0):m['x'] + m['w']] = True
    return covered


def grey(a: np.ndarray) -> np.ndarray:
    return a[..., :3].astype(np.float64) @ np.array([0.299, 0.587, 0.114])


def block_ssim(ref: np.ndarray, app: np.ndarray, covered: np.ndarray, block: int) -> float:
    """Mean SSIM of `block` px blocks of grey, each over its unmasked pixels; mostly masked blocks are skipped."""
    h, w = covered.shape
    pad = ((0, -h % block), (0, -w % block))
    real = np.pad(np.ones((h, w), bool), pad)
    valid = np.pad(~covered, pad)

    def blocks(x: np.ndarray) -> np.ndarray:
        nby, nbx = x.shape[0] // block, x.shape[1] // block
        return x.reshape(nby, block, nbx, block).swapaxes(1, 2).reshape(nby * nbx, block * block)

    gx, gy = blocks(np.pad(grey(ref), pad)), blocks(np.pad(grey(app), pad))
    v, r = blocks(valid).astype(np.float64), blocks(real).sum(1)
    n = v.sum(1)
    keep = (n >= 2) & (r - n <= BLOCK_MASKED_MAX * r)
    if not keep.any():
        return 1.0
    gx, gy, v, n = gx[keep], gy[keep], v[keep], n[keep]
    mx, my = (gx * v).sum(1) / n, (gy * v).sum(1) / n
    dx, dy = gx - mx[:, None], gy - my[:, None]
    vx, vy = (dx * dx * v).sum(1) / n, (dy * dy * v).sum(1) / n
    cov = (dx * dy * v).sum(1) / n
    c1, c2 = (0.01 * 255) ** 2, (0.03 * 255) ** 2
    s = ((2 * mx * my + c1) * (2 * cov + c2)) / ((mx * mx + my * my + c1) * (vx + vy + c2))
    return float(s.mean())


def score(ref: np.ndarray, app: np.ndarray, covered: np.ndarray, tolerance: int, block: int) -> tuple[float, float, np.ndarray]:
    """(pixel %, block SSIM, per-pixel max channel difference) on the unmasked pixels."""
    diff = np.abs(ref.astype(np.int16) - app.astype(np.int16)).max(-1)
    open_px = ~covered
    total = int(open_px.sum())
    pixel = 100.0 if total == 0 else 100.0 * int(((diff <= tolerance) & open_px).sum()) / total
    return pixel, block_ssim(ref, app, covered, block), diff


def heatmap(app: np.ndarray, diff: np.ndarray, covered: np.ndarray, tolerance: int) -> Image.Image:
    """App capture faded to grey, deviations over the tolerance from yellow to red, masks hatched."""
    out = (0.35 * grey(app) + 0.65 * 255)[..., None].repeat(3, -1)
    t = np.clip((diff.astype(np.float64) - tolerance) / 112.0, 0, 1)[..., None]
    hot = np.concatenate([np.full_like(t, 255.0), 220.0 * (1 - t), np.zeros_like(t)], -1)
    out = np.where((diff > tolerance)[..., None], 0.15 * out + 0.85 * hot, out)
    h, w = covered.shape
    yy, xx = np.mgrid[0:h, 0:w]
    stripe = (((xx + yy) // 6) % 2 == 0)[..., None]
    hatch = np.where(stripe, np.array([200.0, 60.0, 200.0]), np.array([235.0, 235.0, 235.0]))
    out = np.where(covered[..., None], 0.5 * out + 0.5 * hatch, out)
    return Image.fromarray(out.round().astype(np.uint8))


# ---------------------------------------------------------------- captures


def src_hash(cfg: Config) -> str:
    """sha256 over path + content of every tracked or untracked (not ignored) file under hash_paths."""
    listed = subprocess.run(
        ['git', 'ls-files', '-z', '--cached', '--others', '--exclude-standard', '--', *cfg.hash_paths],
        cwd=cfg.root, capture_output=True, check=True,
    ).stdout.decode()
    digest = hashlib.sha256()
    for rel in sorted({p for p in listed.split('\0') if p}):
        f = cfg.root / rel
        if f.is_file():
            digest.update(rel.encode() + b'\0' + f.read_bytes() + b'\0')
    return digest.hexdigest()


def evaluate(cfg: Config, pair: dict, current_hash: str) -> dict:
    """Scores one pair and writes its heatmap; `status` is PASS or FAIL with `reason`."""
    ref, (_, _, w, h) = artboard_window(cfg, pair)
    masks = pair.get('masks', [])
    row = {'id': pair['id'], 'artboard': Path(pair['artboard']).stem, 'pixel': None, 'ssim': None,
           'status': 'FAIL', 'reason': '', 'masks': masks}
    shot, sidecar = cfg.evidence / 'app' / f"{pair['id']}.png", cfg.evidence / 'app' / f"{pair['id']}.json"
    if not shot.is_file() or not sidecar.is_file():
        row['reason'] = 'missing capture'
        return row
    app = load_rgb(shot)
    if app.shape[:2] != (h, w):
        row['reason'] = f'capture is {app.shape[1]}x{app.shape[0]}, artboard window is {w}x{h}'
        return row
    c = pair.get('crop') or {'x': 0, 'y': 0, 'w': w, 'h': h}
    x, y, cw, ch = c['x'], c['y'], c['w'], c['h']
    covered = mask_array(w, h, masks)[y:y + ch, x:x + cw]
    ref, app = ref[y:y + ch, x:x + cw], app[y:y + ch, x:x + cw]
    pixel, ssim, diff = score(ref, app, covered, cfg.tolerance, cfg.block)
    row['pixel'], row['ssim'] = pixel, ssim
    (cfg.evidence / 'diff').mkdir(parents=True, exist_ok=True)
    heatmap(app, diff, covered, cfg.tolerance).quantize(colors=64).save(cfg.evidence / 'diff' / f"{pair['id']}.png", optimize=True)
    if json.loads(sidecar.read_text()).get('src_hash') != current_hash:
        row['reason'] = 'stale capture'
    elif pixel < cfg.pixel_min or ssim < cfg.ssim_min:
        row['reason'] = 'below threshold'
    else:
        row['status'] = 'PASS'
    return row


# ---------------------------------------------------------------- report


def mask_summary(masks: list[dict]) -> str:
    native = sum(1 for m in masks if m.get('phase') == 'native')
    parts = [f'native window chrome ×{native}'] if native else []
    for m in masks:
        if m.get('phase') == 'native':
            continue
        label = m.get('reason', 'masked') + (f" ({m['phase']})" if m.get('phase') else '')
        if label not in parts:
            parts.append(label)
    return '; '.join(parts) or '—'


def write_report(cfg: Config, rows: list[dict], current_hash: str) -> Path:
    passed = sum(r['status'] == 'PASS' for r in rows)
    out = [
        f'# {cfg.title}',
        '',
        f'Written by the ui-fidelity skill (`compare.py --config {cfg.path.relative_to(cfg.root)}`); captures by its `capture.js`.',
        f'Gate per pair: ≥ {cfg.pixel_min:g} % of unmasked pixels within {cfg.tolerance}/255 on every channel and mean grey '
        f'SSIM over {cfg.block} px blocks ≥ {cfg.ssim_min:g}. Heatmaps in `diff/` hatch masked areas.',
        f'Source hash `{current_hash[:16]}` ({", ".join(cfg.hash_paths)}).',
        '',
        f'**{passed} / {len(rows)} pairs pass.**',
        '',
        '| id | artboard | pixel % | SSIM | result | images | masked areas |',
        '|---|---|---|---|---|---|---|',
    ]
    for r in rows:
        pixel = '—' if r['pixel'] is None else f"{r['pixel']:.2f}"
        ssim = '—' if r['ssim'] is None else f"{r['ssim']:.3f}"
        result = r['status'] + (f" ({r['reason']})" if r['reason'] and r['reason'] != 'below threshold' else '')
        images = f"[app](app/{r['id']}.png) · [diff](diff/{r['id']}.png)" if r['pixel'] is not None else '—'
        out.append(f"| {r['id']} | {r['artboard']} | {pixel} | {ssim} | {result} | {images} | {mask_summary(r['masks'])} |")
    path = cfg.evidence / 'REPORT.md'
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text('\n'.join(out) + '\n')
    return path


# ---------------------------------------------------------------- self-test


def self_test() -> int:
    failures = []

    def check(name: str, ok: bool, detail: str = '') -> None:
        print(f"{'ok  ' if ok else 'FAIL'} {name}{' — ' + detail if detail else ''}")
        if not ok:
            failures.append(name)

    tol, blk, pmin, smin = DEFAULTS['tolerance'], DEFAULTS['block'], DEFAULTS['pixel_min'], DEFAULTS['ssim_min']
    rng = np.random.default_rng(45)
    h, w = 240, 320
    img = np.full((h, w, 3), 246, np.uint8)
    for _ in range(40):  # panels and controls
        y, x = rng.integers(0, h - 20), rng.integers(0, w - 40)
        img[y:y + rng.integers(8, 20), x:x + rng.integers(20, 40)] = rng.integers(0, 256, 3)
    for y in range(6, h - 10, 14):  # text-like lines
        x = int(rng.integers(4, 40))
        glyphs = rng.random((9, int(rng.integers(80, w - x - 4)))) < 0.35
        img[y:y + 9, x:x + glyphs.shape[1]][glyphs] = 30
    none = np.zeros((h, w), bool)

    p, s, _ = score(img, img.copy(), none, tol, blk)
    check('identical image scores 100 % / 1.0', p == 100.0 and abs(s - 1.0) < 1e-9, f'{p:.2f} {s:.4f}')
    shifted = np.full_like(img, 246)
    shifted[:, 3:] = img[:, :-3]
    p, s, _ = score(img, shifted, none, tol, blk)
    check('3 px shift fails', p < pmin or s < smin, f'{p:.2f} {s:.4f}')
    region = {'x': 128, 'y': 90, 'w': 64, 'h': 60}  # 5 % of the image
    recoloured = img.copy()
    sl = (slice(region['y'], region['y'] + region['h']), slice(region['x'], region['x'] + region['w']))
    recoloured[sl] = (recoloured[sl].astype(np.int16) + 128) % 256
    p, s, _ = score(img, recoloured, none, tol, blk)
    check('recoloured 5 % region fails', (p < pmin or s < smin) and abs(p - 95.0) < 1e-6, f'{p:.2f} {s:.4f}')
    p, s, _ = score(img, recoloured, mask_array(w, h, [region]), tol, blk)
    check('mask over the recoloured region passes', p == 100.0 and abs(s - 1.0) < 1e-9, f'{p:.2f} {s:.4f}')
    p, s, _ = score(img, recoloured, mask_array(w, h, [dict(region, x=8, y=8)]), tol, blk)
    check('mask elsewhere still fails', p < pmin or s < smin, f'{p:.2f} {s:.4f}')

    desk = np.zeros((300, 400, 3), np.uint8)
    desk[:] = (81, 101, 123)
    desk[:24] = (201, 211, 225)
    desk[34:234, 12:312] = img[:200, :300]
    check('desk mode finds the window', find_frame(desk, {'mode': 'desk'}) == (12, 34, 300, 200), str(find_frame(desk, {'mode': 'desk'})))
    check('desk mode without desk is one frame', find_frame(img, {'mode': 'desk'}) == (0, 0, w, h))
    check('full mode is the whole artboard', find_frame(desk, {'mode': 'full'}) == (0, 0, 400, 300))

    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        Image.fromarray(img).save(tmp / 'Board.png')
        (tmp / 'src').mkdir()
        (tmp / 'src' / 'a.txt').write_text('a')
        cfg_path = tmp / 'fidelity.json'
        cfg_path.write_text(json.dumps({'evidence': 'ev', 'hash_paths': ['src'], 'pairs': [{'id': 'x', 'artboard': 'Board.png'}]}))
        cfg = Config(cfg_path)
        cfg.root = tmp  # not a git repo: pin the root the paths resolve against
        cfg.evidence = tmp / 'ev'
        pair = cfg.pairs[0]
        (cfg.evidence / 'app').mkdir(parents=True)
        Image.fromarray(img).save(cfg.evidence / 'app' / 'x.png')
        check('missing sidecar fails', evaluate(cfg, pair, 'cafe')['reason'] == 'missing capture')
        (cfg.evidence / 'app' / 'x.json').write_text(json.dumps({'src_hash': 'cafe'}))
        r = evaluate(cfg, pair, 'cafe')
        check('fresh identical capture passes', r['status'] == 'PASS', r['reason'])
        check('heatmap written', (cfg.evidence / 'diff' / 'x.png').is_file())
        r = evaluate(cfg, pair, 'beef')
        check('sidecar hash differs → stale', r['status'] == 'FAIL' and r['reason'] == 'stale capture', r['reason'])
        Image.fromarray(recoloured).save(cfg.evidence / 'app' / 'x.png')
        r = evaluate(cfg, dict(pair, crop=region, masks=[region]), 'cafe')
        check('crop scores only its area', r['status'] == 'PASS' and r['pixel'] == 100.0, f"{r['pixel']}")
        r = evaluate(cfg, dict(pair, crop=region), 'cafe')
        check('crop over a deviation fails', r['status'] == 'FAIL' and r['pixel'] == 0.0, f"{r['pixel']}")
        Image.fromarray(img[:100]).save(cfg.evidence / 'app' / 'x.png')
        r = evaluate(cfg, pair, 'cafe')
        check('wrong capture size fails', r['status'] == 'FAIL' and r['reason'].startswith('capture is 320x100'), r['reason'])

    print('self-test', 'FAILED' if failures else 'passed')
    return 1 if failures else 0


# ---------------------------------------------------------------- main


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    ap.add_argument('--config', default='fidelity.json', help='config file (default: ./fidelity.json)')
    ap.add_argument('--only', help='comma-separated pair ids or `screen` values to gate (default: all)')
    ap.add_argument('--report-only', action='store_true', help='write diffs and REPORT.md, always exit 0')
    ap.add_argument('--self-test', action='store_true', help='check the scoring on synthetic images')
    ap.add_argument('--hash', action='store_true', help='print the current source hash (capture.js stores it)')
    ap.add_argument('--frame', metavar='ID', help='print the capture viewport WxH of a pair')
    args = ap.parse_args()

    if args.self_test:
        return self_test()
    cfg = Config(Path(args.config).resolve())
    if args.hash:
        print(src_hash(cfg))
        return 0
    if args.frame:
        pair = next((p for p in cfg.pairs if p['id'] == args.frame), None)
        if pair is None:
            print(f'unknown pair {args.frame}', file=sys.stderr)
            return 2
        _, (_, _, w, h) = artboard_window(cfg, pair)
        print(f'{w}x{h}')
        return 0

    selected = cfg.pairs
    if args.only:
        wanted = {s.strip() for s in args.only.split(',') if s.strip()}
        known = {p['id'] for p in cfg.pairs} | {p.get('screen') for p in cfg.pairs}
        unknown = wanted - known
        if unknown:
            print(f"unknown pair ids/screens: {', '.join(sorted(unknown))}", file=sys.stderr)
            return 2
        selected = [p for p in cfg.pairs if p['id'] in wanted or p.get('screen') in wanted]
    current = src_hash(cfg)
    rows = [evaluate(cfg, p, current) for p in cfg.pairs]
    report = write_report(cfg, rows, current)
    gated = [r for r, p in zip(rows, cfg.pairs) if p in selected]
    for r in gated:
        pixel = '—' if r['pixel'] is None else f"{r['pixel']:6.2f}%"
        ssim = '—' if r['ssim'] is None else f"{r['ssim']:.3f}"
        print(f"{r['status']}  {r['id']:<26} pixel {pixel:>8}  ssim {ssim:>5}  {r['reason']}")
    failed = [r for r in gated if r['status'] != 'PASS']
    print(f'{len(gated) - len(failed)} / {len(gated)} pass · report {report.relative_to(cfg.root)}')
    return 0 if args.report_only or not failed else 1


if __name__ == '__main__':
    sys.exit(main())
