// Captures the app side of the mockup fidelity gate (compare.py) with omp's own headless browser.
//
// From omp eval (JS), with the app's dev server running:
//   const { capture } = await import(`${process.env.HOME}/.omp/skills/ui-fidelity/scripts/capture.js`);
//   await capture({ browser, config: 'fidelity.json', only: ['main'] }); // omit `only` for every pair
// then, from any shell:  python3 ~/.omp/skills/ui-fidelity/scripts/compare.py --config fidelity.json
//
// For each selected pair it opens `url` (config template; `{field}` takes the pair's field) at a
// viewport the size of the artboard window (`compare.py --frame <id>`), waits for the config's
// `ready` selector, web fonts and two frames, then writes <evidence>/app/<id>.png and <id>.json
// carrying the source hash (`compare.py --hash`) the capture was taken at.
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const COMPARE = join(dirname(fileURLToPath(import.meta.url)), 'compare.py');

/** Captures every selected pair (`only`: pair ids or `screen` values); returns their ids. */
export async function capture({ browser, config = 'fidelity.json', only, name = 'ui-fidelity' }) {
  const cfgPath = resolve(config);
  const compare = (...args) => {
    const run = Bun.spawnSync(['python3', COMPARE, '--config', cfgPath, ...args]);
    if (run.exitCode !== 0) throw new Error(`compare.py ${args.join(' ')}: ${run.stderr.toString()}`);
    return run.stdout.toString().trim();
  };
  const cfg = JSON.parse(readFileSync(cfgPath, 'utf8'));
  if (!cfg.url) throw new Error(`${cfgPath}: "url" (template, e.g. http://localhost:5173/?fixture={screen}) is required`);
  const pairs = cfg.pairs.filter((p) => !only?.length || only.includes(p.id) || only.includes(p.screen));
  if (!pairs.length) throw new Error(`no pair matches ${JSON.stringify(only)}`);
  const top = Bun.spawnSync(['git', 'rev-parse', '--show-toplevel'], { cwd: dirname(cfgPath) });
  const root = top.exitCode === 0 ? top.stdout.toString().trim() : dirname(cfgPath);
  const out = join(root, cfg.evidence ?? 'evidence/fidelity', 'app');
  const srcHash = compare('--hash');
  mkdirSync(out, { recursive: true });
  // `own`: omp's headless browser, never the user's Chrome through the relay.
  const tab = await browser.open({ name, app: 'own' });
  const done = [];
  try {
    for (const pair of pairs) {
      const [width, height] = compare('--frame', pair.id).split('x').map(Number);
      const url = cfg.url.replace(/\{(\w+)\}/g, (_, k) => {
        if (pair[k] === undefined) throw new Error(`pair ${pair.id} has no "${k}" for the url template`);
        return encodeURIComponent(pair[k]);
      });
      await tab.emulate({ viewport: { width, height } });
      await tab.goto(url);
      if (cfg.ready) await tab.waitFor(cfg.ready);
      await tab.evaluate(async () => {
        await document.fonts.ready;
        await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
      });
      // screenshot() returns a temp file; its `path` option is not honoured.
      copyFileSync(await tab.screenshot({ silent: true }), join(out, `${pair.id}.png`));
      const sidecar = { id: pair.id, url, viewport: { width, height }, src_hash: srcHash };
      writeFileSync(join(out, `${pair.id}.json`), JSON.stringify(sidecar, null, 2) + '\n');
      done.push(pair.id);
    }
  } finally {
    await tab.close();
  }
  return done;
}
