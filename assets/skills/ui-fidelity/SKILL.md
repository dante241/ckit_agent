---
name: ui-fidelity
description: "Mockup fidelity gate for a UI: capture each screen with omp's headless browser and score it against its design artboard (pixel tolerance + block SSIM, masks, heatmaps, stale-capture check). Use when a phase/task must prove the app matches a mockup, when /feature plan writes a 'matches the mockup' AC, or when asked how close the UI is to the design."
---

# ui-fidelity — app vs mockup, by numbers

Two scripts, one config per repo. Scoring is generic; **the project supplies the fixture mode** (a URL
that renders one screen with the mockup's sample data, no backend) and the artboard PNGs.

| Script | Runs in | Does |
|---|---|---|
| `scripts/capture.js` | omp `eval` (JS) — needs the `browser` global | opens each pair's URL in omp's own headless browser (`app: "own"`, never the user's Chrome) at the artboard window size, waits for `ready` + fonts + 2 frames, saves `<evidence>/app/<id>.png` + `<id>.json` (source hash) |
| `scripts/compare.py` | any shell / `[verify:]` / `engine_verify` | scores every pair, writes `<evidence>/diff/<id>.png` heatmaps + `<evidence>/REPORT.md`, exit 1 when a selected pair fails |

Needs Python 3 with Pillow + numpy (`python3 -c "import PIL, numpy"`).

## Config (`fidelity.json`, paths relative to the git root)

```json
{
  "title": "Mockup fidelity — M4 (AC-12)",
  "url": "http://localhost:5173/?fixture={screen}&theme={theme}",
  "ready": "html[data-fixture-ready]",
  "evidence": "agents/planning/<slug>/phases/M4-ui/evidence/fidelity",
  "hash_paths": ["app/ui/src", "locales"],
  "thresholds": { "pixel_min": 98, "tolerance": 16, "ssim_min": 0.95, "block": 16 },
  "frame": { "mode": "full" },
  "pairs": [
    { "id": "main-light", "screen": "main", "theme": "light", "artboard": "docs/design/Main.png",
      "crop": { "x": 0, "y": 0, "w": 1280, "h": 760 },
      "masks": [ { "x": 14, "y": 14, "w": 66, "h": 26, "reason": "traffic lights", "phase": "native" } ] }
  ]
}
```

- `url`: `{field}` takes that field of the pair (any extra pair field works: `screen`, `theme`, `lang`…).
- `hash_paths` (required): the UI sources. A capture taken before they last changed is `stale capture` → FAIL, so a green gate always means "this code, captured now".
- `thresholds`: the user's call (gate 2 of `/feature plan`); defaults shown. `tolerance` is per channel, max of R/G/B.
- `frame.mode`: `full` = the whole artboard is the window; `desk` = a window drawn on a desktop wallpaper under a menu bar (`menu_bar` px, default 26) — the window is found automatically. A pair may override `frame`.
- `crop` / `masks` are in artboard-window pixels. Every mask states `reason`; `phase: "native"` for OS window chrome the browser cannot draw, a phase id for content that lands later. Masking to pass a gate is a review finding.

## Run

```js
// eval (JS), dev server already running
const { capture } = await import(`${process.env.HOME}/.omp/skills/ui-fidelity/scripts/capture.js`);
await capture({ browser, config: 'fidelity.json', only: ['main'] }); // only = pair ids or `screen` values; omit for all
```
```bash
python3 ~/.omp/skills/ui-fidelity/scripts/compare.py --config fidelity.json --only main   # gate (exit 1 on FAIL)
python3 ~/.omp/skills/ui-fidelity/scripts/compare.py --config fidelity.json --report-only # scores, never fails
python3 ~/.omp/skills/ui-fidelity/scripts/compare.py --self-test                           # the scorer itself
```

`--frame <id>` prints a pair's capture size; `--hash` the current source hash.

## Rules

- Capture, then compare, in the same task: `compare.py` alone after a code change reports `stale capture`, never a stale PASS.
- Read the heatmap (`diff/<id>.png`: yellow→red over tolerance, purple hatch = masked) before changing code; fix the biggest red area first.
- A task's `[verify:]` runs `compare.py --only <its screens>`; the dev agent runs `capture` first (eval), since verify commands have no `browser`.
- Native window effects (vibrancy, traffic lights, rounded corners) are masked `native` and stay `[manual]` — never capture native windows.
