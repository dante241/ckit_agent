// gw-prewarm — omp/pi extension: lets omp keep a 9router ai-gateway Claude
// model's prompt cache warm with a `max_tokens: 0` pre-warm.
//
// omp refreshes a 5-minute cache entry shortly before it expires. It sends the
// cheap `max_tokens: 0` pre-warm (reads the prompt, bills no output) only to a
// provider's own endpoint; toward any other base URL it re-sends the whole
// request with a one-token cap, and the model still writes output. This
// extension gives each ai-gateway `anthropic-messages` provider in
// ~/.omp/agent/models.yml (e.g. cloudgo-cc) the `prompt-cache-prewarm` rule and
// names the gateway host in `endpoint-hosts`. The gateway passes
// `max_tokens: 0` to Anthropic unchanged. A model whose thinking Anthropic
// refuses the pre-warm for falls back to omp's replay by itself.
import { readFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import type { ExtensionAPI } from "@oh-my-pi/pi-coding-agent";

interface ProviderConf {
  baseUrl: string;
  api: string;
}

// Indent-aware scan of the `providers:` block in ~/.omp/agent/models.yml,
// capturing each provider's baseUrl + api. Intentionally tiny (no YAML dep).
function loadProviders(): Record<string, ProviderConf> {
  const out: Record<string, ProviderConf> = {};
  let text: string;
  try {
    text = readFileSync(join(homedir(), ".omp/agent/models.yml"), "utf8");
  } catch {
    return out;
  }
  let inProviders = false;
  let cur: string | undefined;
  for (const line of text.split(/\r?\n/)) {
    if (/^providers:\s*$/.test(line)) {
      inProviders = true;
      continue;
    }
    if (!inProviders) continue;
    if (/^\S/.test(line)) break; // dedent to a new top-level key ends providers:
    const header = line.match(/^ {2}([A-Za-z0-9_.-]+):\s*$/);
    if (header) {
      cur = header[1];
      out[cur] = { baseUrl: "", api: "" };
      continue;
    }
    if (!cur) continue;
    const field = line.match(/^ {4}(baseUrl|api):\s*(\S+)\s*$/);
    if (field) out[cur][field[1] as keyof ProviderConf] = field[2];
  }
  return out;
}

// Rule directives for an ai-gateway Claude provider (gateway host or a `/llm/`
// path, the same test as gw-quota); undefined for any other provider.
function prewarmRules(p: ProviderConf): Record<string, unknown> | undefined {
  if (p.api !== "anthropic-messages" || !/ai-gateway|\/llm\//.test(p.baseUrl)) return undefined;
  try {
    return { "prompt-cache-prewarm": true, "endpoint-hosts": [new URL(p.baseUrl).hostname] };
  } catch {
    return undefined;
  }
}

export default function gwPrewarmExtension(pi: ExtensionAPI): void {
  pi.setLabel("gw-prewarm");
  for (const [name, conf] of Object.entries(loadProviders())) {
    const rules = prewarmRules(conf);
    if (!rules) continue;
    try {
      pi.registerProvider(name, { rules });
    } catch {
      /* omp without provider rules: the warmer keeps its replay */
    }
  }
}
