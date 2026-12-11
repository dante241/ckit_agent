// cloudgo-gateway — omp extension: the team's ai-gateway as an omp vendor.
//
// Registers two providers, `cloudgo-cc` (Claude, Anthropic Messages) and
// `cloudgo-cx` (Codex, OpenAI Responses), so they show in /login and /model
// like omp's own vendors; nothing about them lives in ~/.omp/agent/models.yml.
//
// - Login: /login → "CloudGO Gateway" asks for the gateway key. omp stores it
//   in its credential store (agent.db); the sibling provider gets the same key
//   through `omp auth import`, since one key serves both legs.
// - Models: each provider's model list comes from the gateway's
//   GET {baseUrl}/models. omp registers the entries that carry an `omp`
//   definition (name, window, thinking, price, image budget, prompt cache) —
//   the gateway decides which models a key may use and how omp drives them.
// - Headers: every request states the ckit release and the omp build. The
//   gateway refuses omp requests from outdated clients.
// - Prompt cache: the Claude provider asks omp to refresh the cache with a
//   `max_tokens: 0` pre-warm (the gateway passes it through) instead of a
//   replay that bills output, with the gateway host as its endpoint. omp 19.5
//   renamed the rule (`prompt-cache-prewarm: true` → `prompt-cache-refresh:
//   "prewarm"`) and rejects the other name, so it follows the running build.
//
// ckit writes the gateway URL and its own version into this file when it
// deploys it (`ckit up`, `ckit harness gateway url <URL>`); the URL is not part
// of the ckit sources. Without a URL the extension registers nothing.
import { execFile } from "node:child_process";
import type { ExtensionAPI } from "@oh-my-pi/pi-coding-agent";

const GATEWAY = "__CKIT_GATEWAY_URL__";
const CKIT_VERSION = "__CKIT_VERSION__";

interface Leg {
  provider: string;
  path: string;
  api: "anthropic-messages" | "openai-responses";
  label: string;
}

const LEGS: Leg[] = [
  { provider: "cloudgo-cc", path: "/claude/v1", api: "anthropic-messages", label: "Claude" },
  { provider: "cloudgo-cx", path: "/codex/v1", api: "openai-responses", label: "Codex" },
];

// One entry of GET /models; `omp` is present only for models omp should offer.
interface GatewayModel {
  id: string;
  omp?: Record<string, unknown>;
}

// omp's compiled binary is process.execPath; under `bun cli.js` fall back to PATH.
function ompBin(): string {
  return /(^|[\\/])omp(\.exe)?$/.test(process.execPath) ? process.execPath : "omp";
}

// omp 19.5 renamed the pre-warm rule; each build rejects the other's name.
function prewarmRule(pi: ExtensionAPI): Record<string, unknown> {
  const v = String((pi as { pi?: { VERSION?: unknown } }).pi?.VERSION ?? "").split(".").map(Number);
  const renamed = v[0] > 19 || (v[0] === 19 && v[1] >= 5);
  return renamed ? { "prompt-cache-refresh": "prewarm" } : { "prompt-cache-prewarm": true };
}

// Store `key` as the login of `providers` through omp's own credential import.
function importKey(providers: string[], key: string): Promise<void> {
  const doc = JSON.stringify({
    version: 1,
    credentials: providers.map((provider) => ({ provider, credential: { type: "api_key", key, source: "login" } })),
  });
  return new Promise((resolve, reject) => {
    const child = execFile(ompBin(), ["auth", "import", "-"], { timeout: 30_000 }, (err) =>
      err ? reject(err) : resolve(),
    );
    child.stdin?.end(doc);
  });
}

async function fetchModels(baseUrl: string, apiKey: string | undefined) {
  // An empty answer replaces this provider's roster with nothing until omp's
  // next refresh; a failure keeps trying, so a later login shows the models.
  if (!apiKey) throw new Error("not logged in: /login → CloudGO Gateway");
  const res = await fetch(`${baseUrl}/models`, {
    headers: { authorization: `Bearer ${apiKey}`, "x-api-key": apiKey },
  });
  if (!res.ok) throw new Error(`GET ${baseUrl}/models: HTTP ${res.status}`);
  const { data } = (await res.json()) as { data?: GatewayModel[] };
  return (data ?? []).filter((m) => m.omp).map((m) => ({ ...m.omp, id: m.id }));
}

export default function cloudgoGateway(pi: ExtensionAPI): void {
  pi.setLabel("cloudgo-gateway");
  if (!/^https?:\/\//.test(GATEWAY)) return;
  const root = GATEWAY.replace(/\/+$/, "");
  const host = new URL(root).hostname;
  const prewarm = prewarmRule(pi);

  for (const leg of LEGS) {
    const baseUrl = root + leg.path;
    const siblings = LEGS.filter((l) => l !== leg).map((l) => l.provider);
    const claude = leg.api === "anthropic-messages";
    pi.registerProvider(leg.provider, {
      baseUrl,
      api: leg.api,
      authHeader: claude,
      headers: { "X-Ckit-Version": CKIT_VERSION, "X-Omp-Version": "!omp --version" },
      ...(claude ? { rules: { ...prewarm, "endpoint-hosts": [host] } } : {}),
      oauth: {
        name: `CloudGO Gateway (${leg.label})`,
        async login(cb) {
          const key = (await cb.onPrompt({ message: "CloudGO gateway key" })).trim();
          if (key) await importKey(siblings, key).catch(() => undefined);
          return key;
        },
      },
      fetchDynamicModels: (apiKey) => fetchModels(baseUrl, apiKey),
    } as Parameters<ExtensionAPI["registerProvider"]>[1]);
  }
}
