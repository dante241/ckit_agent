// ckit Board in omp. Two modes, picked at load:
//  - Coordinator (env CKIT_BOARD_API, set by the Board for its coordinator
//    session, loaded with `--no-extensions -e`): the assistant's board tools.
//  - Boss (every interactive omp session, deployed to ~/.omp/agent/extensions):
//    footer line, "needs you" notices, /board and /pms, plus the same tools with
//    every state change gated by the boss's own confirm.
// Headless Board step runs (env CKIT_BOARD_STAGE) get nothing: a Dev agent must
// never hold board_approve. Everything is a call to the dashboard's HTTP API;
// the dashboard (Rust) owns the rules and the state.
import { mkdirSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";
import type { ExtensionAPI, ExtensionContext } from "@oh-my-pi/pi-coding-agent";

type Api = (method: "GET" | "POST", path: string, body?: unknown) => Promise<any>;

function client(base: string, root: () => string): Api {
  return async (method, path, body) => {
    const r0 = root();
    const q = r0 ? `${path.includes("?") ? "&" : "?"}root=${encodeURIComponent(r0)}` : "";
    const r = await fetch(`${base}${path}${q}`, {
      method,
      headers: body === undefined ? undefined : { "content-type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
      signal: AbortSignal.timeout(method === "GET" ? 8000 : 120000),
    });
    const raw = await r.text();
    if (!r.ok) throw new Error(raw || `HTTP ${r.status}`);
    return raw ? JSON.parse(raw) : null;
  };
}

const text = (s: string) => ({ content: [{ type: "text" as const, text: s }] });

export default function (pi: ExtensionAPI) {
  if (process.env.CKIT_BOARD_STAGE) return;
  if (process.env.CKIT_BOARD_API) return coordinator(pi, process.env.CKIT_BOARD_API);
  boss(pi, (process.env.CKIT_BOARD_URL || "http://127.0.0.1:8731").replace(/\/+$/, ""));
}

// ── Shared tools ────────────────────────────────────────────────────────────

/** `gate`: runs before a state change; a refusal string aborts it. */
function registerTools(pi: ExtensionAPI, call: Api, who: string, gate: (ctx: ExtensionContext, what: string) => Promise<string | null>) {
  const { z } = pi.zod;
  const safe = (f: () => Promise<string>) => f().then(text, (e: Error) => text(`ERROR ${e.message}`));
  const guarded = (ctx: ExtensionContext, what: string, f: () => Promise<string>) =>
    safe(async () => (await gate(ctx, what)) ?? (await f()));
  const id = z.string().describe("task id, e.g. T-003");

  pi.registerTool({
    name: "board_status",
    label: "Board: status",
    description: "All tasks of this project: id, stage, status, paused, open questions, phase progress, cost.",
    parameters: z.object({}),
    execute: () =>
      safe(async () => {
        const d = await call("GET", "/api/board");
        const lines = (d.tasks ?? []).map(
          (t: any) =>
            `${t.id} [${t.stage}/${t.status}${t.asking ? ` · ${t.asking} câu hỏi chờ sếp` : ""}${t.phase ? ` · ${t.phase}` : ""}${t.progress ? ` ${t.progress.done}/${t.progress.total}` : ""}] ${t.title} — $${(t.cost ?? 0).toFixed(2)}${t.note ? ` (${t.note})` : ""}`,
        );
        return lines.length ? lines.join("\n") : "(no tasks)";
      }),
  });

  pi.registerTool({
    name: "board_task",
    label: "Board: task detail",
    description: "One task: steps, stage/status, open questions (asks), last thread messages, document names, and the tail of the current run log.",
    parameters: z.object({ id, log_lines: z.number().int().min(0).max(200).default(40) }),
    execute: (_i, p) =>
      safe(async () => {
        const d = await call("GET", `/api/board/${p.id}`);
        const t = d.task;
        const log = p.log_lines ? await call("GET", `/api/board/${p.id}/log`) : null;
        const asks = (t.asks ?? []).filter((a: any) => a.status === "answering" || a.status === "boss");
        return [
          `${t.id} ${t.title}`,
          `stage=${t.stage} status=${t.status} paused=${!!t.paused}${t.paused ? ` paused_by=${t.paused_by || "-"}${t.paused_by === "new" ? " (chưa bắt đầu: chờ sếp bấm Bắt đầu)" : ""}` : ""} steps=${(t.steps ?? []).join("→")} branch=${t.branch ?? "-"} cost=$${t.cost.toFixed(2)}${d.phase ? ` phase=${d.phase}` : ""}${d.progress ? ` ${d.progress.done}/${d.progress.total}` : ""}`,
          `request: ${t.request}`,
          asks.length ? `open questions (the Leader answers them, not you):\n${asks.map((a: any) => `- ${a.id} (${a.from}→${a.to}, ${a.status}): ${a.question}`).join("\n")}` : "open questions: none",
          `docs: ${(d.docs ?? []).map((x: any) => x.name).join(", ") || "-"} (read them from the project's planning tree / .cache/ckit/board/${t.id}/)`,
          `thread (last 12):\n${(t.thread ?? []).slice(-12).map((m: any) => `[${m.from}] ${m.text}`).join("\n\n")}`,
          log ? `run log tail${log.running ? " (running)" : ""}:\n${(log.lines ?? []).slice(-p.log_lines).map((l: any) => `${l.kind}: ${l.text}`).join("\n")}` : "",
        ].join("\n\n");
      }),
  });

  pi.registerTool({
    name: "board_create",
    label: "Board: create task",
    description:
      "Create a task in this project. `steps` (catalog order) optional: investigate, intake, solution, review, approval, dev, test, security, report, acceptance — omit for the full /feature pipeline. Split big work into independent tasks; tasks in one project run one at a time.",
    parameters: z.object({ title: z.string().min(3), request: z.string().min(10), steps: z.array(z.string()).optional() }),
    execute: (_i, p, _s, _u, ctx) =>
      guarded(ctx, `Tạo task "${p.title}" trên Board?`, async () => {
        const t = await call("POST", "/api/board", { title: p.title, request: p.request, steps: p.steps });
        return `created ${t.id} (${t.steps.join("→")})`;
      }),
  });

  pi.registerTool({
    name: "board_message",
    label: "Board: message / pause a step",
    description:
      "Interject into a task's RUNNING step: kind=note delivers a message into the live agent session (redirect, correction); kind=pause makes it stop at a safe point and wait (killed after 5 min if it does not). Use sparingly — only for real deviation, loops, wasted cost, or the boss's order.",
    parameters: z.object({ id, kind: z.enum(["note", "pause"]), text: z.string().default("") }),
    execute: (_i, p, _s, _u, ctx) =>
      guarded(ctx, `${p.kind === "pause" ? "Tạm dừng" : "Nhắn"} ${p.id}${p.text ? `: ${p.text}` : ""}?`, async () => (await call("POST", `/api/board/${p.id}/inbox`, { kind: p.kind, text: p.text, from: who }), `sent ${p.kind} to ${p.id}`)),
  });

  pi.registerTool({
    name: "board_resume",
    label: "Board: resume paused step",
    description: "Continue a paused step in its own session, optionally with an instruction.",
    parameters: z.object({ id, text: z.string().default("") }),
    execute: (_i, p, _s, _u, ctx) =>
      guarded(ctx, `Cho ${p.id} chạy tiếp?`, async () => (await call("POST", `/api/board/${p.id}/resume`, { kind: "note", text: p.text, from: who }), `resumed ${p.id}`)),
  });

  pi.registerTool({
    name: "board_approve",
    label: who === "coordinator" ? "Board: approve a plan for the boss" : "Board: approve a plan (asks the boss)",
    description:
      who === "coordinator"
        ? "Approve a task waiting at the plan-approval gate, per the delegation policy. Cannot accept (create the merge request): the server refuses."
        : "Ask the boss to approve the plan of a task waiting at the plan-approval gate (a confirm dialog; nothing happens unless the boss clicks). Never accepts / creates merge requests.",
    parameters: z.object({ id }),
    execute: (_i, p, _s, _u, ctx) =>
      guarded(ctx, `Duyệt kế hoạch ${p.id} cho Dev bắt đầu code?`, async () => (await call("POST", `/api/board/${p.id}/approve${who === "coordinator" ? "?by=coordinator" : ""}`), `approved plan of ${p.id}`)),
  });
}

// ── Coordinator ─────────────────────────────────────────────────────────────

function coordinator(pi: ExtensionAPI, base: string) {
  pi.setLabel("ckit board coordinator tools");
  const root = process.env.CKIT_BOARD_ROOT ?? "";
  registerTools(pi, client(base, () => root), "coordinator", async () => null);
}

// ── Boss mode ───────────────────────────────────────────────────────────────

type Summary = { id: string; title: string; stage: string; status: string; asking?: number; paused?: boolean; started?: boolean; note?: string | null; run_started?: string | null; workflow?: any };
type Project = { project: string; name: string; tasks: Summary[] };

const STAGE: Record<string, string> = {
  investigate: "Điều tra", intake: "Tiếp nhận", solution: "Kế hoạch", review: "Phản biện kế hoạch", approval: "Duyệt kế hoạch",
  dev: "Phát triển", test: "Kiểm thử", security: "Review bảo mật", report: "Báo cáo", acceptance: "Nghiệm thu", action: "Tạo MR", done: "Xong", cancelled: "Đã huỷ",
};
const terminal = (t: Summary) => t.status === "done" || t.status === "cancelled" || t.stage === "done" || t.stage === "cancelled";
const needsYou = (t: Summary) => !terminal(t) && ((t.asking ?? 0) > 0 || t.status === "waiting" || t.status === "failed");

/** What the boss is asked for, in one phrase. */
function ask(t: Summary): string {
  if ((t.asking ?? 0) > 0) return `team hỏi bạn ${t.asking} câu`;
  if (t.status === "failed") return `bước ${STAGE[t.stage] ?? t.stage} bị lỗi`;
  if (t.paused) return t.started ? "đang tạm dừng" : "chưa bắt đầu";
  if (t.stage === "approval") return "chờ bạn duyệt kế hoạch";
  if (t.stage === "acceptance") return "chờ bạn nghiệm thu";
  if (t.stage === "investigate") return "Leader đã trả lời";
  return "chờ bạn trả lời";
}

const paint = (sgr: string, s: string) => `\x1b[${sgr}m${s}\x1b[0m`;
const minutes = (iso?: string | null) => (iso ? Math.max(0, Math.round((Date.now() - Date.parse(iso)) / 60000)) : 0);

function boss(pi: ExtensionAPI, base: string) {
  pi.setLabel("ckit board");
  let projects: Project[] = [];
  let here: string | null = null; // the Board project this session works in
  let cwd = "";
  let up = false;
  let seen = new Map<string, string>(); // task key → last "needs you" phrase
  let first = true;
  let timer: ReturnType<typeof setInterval> | undefined;
  let gen = 0;

  const call = client(base, () => here ?? "");
  const callIn = (root: string) => client(base, () => root);

  const confirmGate = async (ctx: ExtensionContext, what: string): Promise<string | null> => {
    if (!ctx.hasUI) return "refused: no interactive boss in this session";
    return (await ctx.ui.confirm("Board", what)) ? null : "the boss declined";
  };
  registerTools(pi, call, "boss", confirmGate);

  function pickHere() {
    let real = cwd;
    try {
      real = realpathSync(cwd);
    } catch {
      /* keep cwd */
    }
    const match = projects
      .filter((p) => real === p.project || real.startsWith(p.project.endsWith("/") ? p.project : `${p.project}/`))
      .sort((a, b) => b.project.length - a.project.length)[0];
    here = match?.project ?? null;
  }

  const scope = () => (here ? projects.filter((p) => p.project === here) : projects);

  function footer(ctx: ExtensionContext) {
    if (!ctx.hasUI) return;
    try {
      if (!up) {
        ctx.ui.setWidget("ckit-board", [paint("90", "Board: chưa chạy (ckit service install)")], { placement: "belowEditor" });
        return;
      }
      const tasks = scope().flatMap((p) => p.tasks).filter((t) => !terminal(t));
      const need = tasks.filter(needsYou);
      const run = tasks.filter((t) => t.status === "running" && !(t.asking ?? 0));
      const queued = tasks.filter((t) => t.status === "queued");
      const parts: string[] = [];
      if (need.length) parts.push(paint("93", `⚠ ${need.length} cần bạn (${need.slice(0, 3).map((t) => t.id).join(", ")})`));
      for (const t of run.slice(0, 2)) parts.push(paint("96", `● ${t.id} ${STAGE[t.stage] ?? t.stage} ${minutes(t.run_started)}'`));
      if (queued.length) parts.push(paint("90", `${queued.length} xếp hàng`));
      const label = here ? `Board ${projects.find((p) => p.project === here)?.name ?? ""}` : "Board";
      ctx.ui.setWidget("ckit-board", [`${paint("90", `${label} ▸`)} ${parts.length ? parts.join(paint("90", " · ")) : paint("90", "không có việc nào chờ bạn")}  ${paint("90", "/board")}`], { placement: "belowEditor" });
    } catch {
      /* torn-down context */
    }
  }

  async function refresh(ctx: ExtensionContext, myGen: number) {
    try {
      const d = await client(base, () => "")("GET", "/api/board/all");
      if (myGen !== gen) return;
      projects = d.projects ?? [];
      up = true;
    } catch {
      up = false;
    }
    pickHere();
    footer(ctx);
    // A task that newly needs the boss: one notice per change.
    const now = new Map<string, string>();
    for (const p of scope()) for (const t of p.tasks) if (needsYou(t)) now.set(`${p.project}|${t.id}`, ask(t));
    if (!first && ctx.hasUI) {
      for (const [k, what] of now) {
        if (seen.get(k) === what) continue;
        const [root, id] = k.split("|");
        const t = projects.find((p) => p.project === root)?.tasks.find((x) => x.id === id);
        if (t) ctx.ui.notify(`🔔 ${t.id} ${t.title}: ${what} (gõ /board)`, t.status === "failed" ? "warning" : "info");
      }
    }
    if (up) {
      seen = now;
      first = false;
    }
  }

  pi.on("session_start", async (_e, ctx) => {
    gen++;
    const myGen = gen;
    cwd = ctx.cwd;
    clearInterval(timer);
    if (!ctx.hasUI) return;
    first = true;
    await refresh(ctx, myGen);
    timer = setInterval(() => void refresh(ctx, myGen), 20000);
    (timer as unknown as { unref?: () => void }).unref?.();
  });
  pi.on("turn_end", async (_e, ctx) => {
    if (ctx.hasUI) void refresh(ctx, gen);
  });
  pi.on("session_shutdown", async (_e, ctx) => {
    gen++;
    clearInterval(timer);
    try {
      ctx.ui.setWidget("ckit-board", undefined);
    } catch {
      /* ignore */
    }
  });

  // ── /board ────────────────────────────────────────────────────────────────

  async function openWeb(root: string, id?: string) {
    const url = `${base}/?page=board${id ? `&task=${encodeURIComponent(id)}&root=${encodeURIComponent(root)}` : ""}`;
    await pi.exec(process.platform === "darwin" ? "open" : "xdg-open", [url]).catch(() => undefined);
  }

  async function boardMenu(ctx: ExtensionContext) {
    await refresh(ctx, gen);
    if (!up) {
      ctx.ui.notify(`Board chưa chạy ở ${base}. Bật bằng \`ckit service install\` (hoặc \`ckit harness web\`).`, "warning");
      return;
    }
    const items: { label: string; root: string; t?: Summary }[] = [];
    const many = scope().length > 1;
    for (const p of scope()) {
      const pre = many ? `[${p.name}] ` : "";
      const live = p.tasks.filter((t) => !terminal(t));
      for (const t of live.filter(needsYou)) items.push({ label: `⚠ ${pre}${t.id}  ${t.title}  ·  ${ask(t)}`, root: p.project, t });
      for (const t of live.filter((t) => t.status === "running" && !needsYou(t))) items.push({ label: `● ${pre}${t.id}  ${t.title}  ·  ${STAGE[t.stage] ?? t.stage} ${minutes(t.run_started)}'`, root: p.project, t });
      for (const t of live.filter((t) => t.status === "queued")) items.push({ label: `○ ${pre}${t.id}  ${t.title}  ·  xếp hàng`, root: p.project, t });
    }
    items.push({ label: "＋ Tạo task từ PMS (/pms)", root: "" }, { label: "↗ Mở Board trên web", root: here ?? "" });
    const pick = await ctx.ui.select(here ? `Board · ${projects.find((p) => p.project === here)?.name}` : "Board · tất cả dự án", items.map((i) => i.label));
    const it = items.find((i) => i.label === pick);
    if (!it) return;
    if (it.label.startsWith("＋")) return pmsMenu(ctx);
    if (!it.t) return openWeb(it.root);
    return taskMenu(ctx, it.root, it.t.id);
  }

  async function taskMenu(ctx: ExtensionContext, root: string, id: string) {
    const api = callIn(root);
    const d = await api("GET", `/api/board/${id}`);
    const t = d.task;
    const asks = (t.asks ?? []).filter((a: any) => a.status === "boss");
    const leader = [...(t.thread ?? [])].reverse().find((m: any) => m.from !== "user" && m.from !== "system");
    const acts: string[] = [];
    if (asks.length) acts.push("Trả lời câu hỏi của team");
    if (t.status === "waiting" && t.stage === "approval" && !asks.length) acts.push("Xem kế hoạch", "Duyệt kế hoạch", "Yêu cầu sửa kế hoạch");
    else if (t.status === "waiting" && t.stage === "acceptance") acts.push("Xem báo cáo", "Nghiệm thu, tạo MR (mở web)", "Yêu cầu sửa");
    else if (t.status === "waiting" && t.paused) acts.push(t.runs?.length ? "Tiếp tục" : "Bắt đầu");
    else if (t.status === "waiting" && t.stage === "investigate" && !asks.length) acts.push("Hỏi tiếp", "Xong, đóng câu hỏi");
    else if (t.status === "waiting" && !asks.length) acts.push("Trả lời Leader");
    if (t.status === "failed") acts.push("Xem lỗi", "Chạy lại");
    if (t.status === "running") acts.push("Nhắn cho bước đang chạy", "Tạm dừng");
    acts.push("Mở trang task trên web");
    const head = `${t.id} ${t.title} · ${STAGE[t.stage] ?? t.stage}${t.note ? ` · ${t.note}` : ""}`;
    const act = await ctx.ui.select(head, acts);
    const done = (msg: string) => {
      ctx.ui.notify(msg, "info");
      void refresh(ctx, gen);
    };
    switch (act) {
      case "Trả lời câu hỏi của team": {
        for (const a of asks) {
          const other = "Trả lời khác…";
          const choice = a.options?.length ? await ctx.ui.select(`${a.id}: ${a.question}`, [...a.options, other]) : other;
          if (choice === undefined) return;
          const answer = choice === other ? await ctx.ui.input(`${a.id}: ${a.question}`, "Câu trả lời của bạn") : choice;
          if (!answer?.trim()) return;
          await api("POST", `/api/board/${id}/asks/${a.id}`, { answer: answer.trim() });
        }
        return done(`✓ Đã trả lời ${asks.length} câu cho ${id}`);
      }
      case "Xem kế hoạch":
      case "Xem báo cáo":
      case "Xem lỗi": {
        const doc = (d.docs ?? []).find((x: any) => x.name === d.focus) ?? (d.docs ?? [])[0];
        const body = act === "Xem lỗi" ? `${t.note ?? ""}\n\n${leader?.text ?? ""}` : doc ? `# ${doc.name}\n\n${doc.content}` : leader?.text ?? "(chưa có tài liệu)";
        await ctx.ui.editor(`${id} · ${act.replace("Xem ", "")}`, body);
        return taskMenu(ctx, root, id);
      }
      case "Xong, đóng câu hỏi":
        await api("POST", `/api/board/${id}/approve`);
        return done(`✓ ${id} đã đóng`);
      case "Duyệt kế hoạch":
        if (await ctx.ui.confirm("Board", `Duyệt kế hoạch ${id} cho Dev bắt đầu code?`)) {
          await api("POST", `/api/board/${id}/approve`);
          return done(`✓ Đã duyệt kế hoạch ${id}, Dev sẽ bắt đầu`);
        }
        return;
      case "Yêu cầu sửa kế hoạch":
      case "Yêu cầu sửa":
      case "Hỏi tiếp":
      case "Trả lời Leader": {
        const msg = await ctx.ui.input(act, act === "Yêu cầu sửa kế hoạch" || act === "Yêu cầu sửa" ? "Cần sửa gì?" : leader?.text?.replace(/\s+/g, " ").slice(0, 120));
        if (!msg?.trim()) return;
        await api("POST", `/api/board/${id}/reply`, { text: msg.trim() });
        return done(`✓ Đã gửi cho Leader của ${id}`);
      }
      case "Bắt đầu":
      case "Tiếp tục":
        await api("POST", `/api/board/${id}/resume`, { kind: "note", text: "" });
        return done(`✓ ${id} đã vào hàng chạy`);
      case "Chạy lại":
        await api("POST", `/api/board/${id}/retry`);
        return done(`✓ ${id} sẽ chạy lại bước ${STAGE[t.stage] ?? t.stage}`);
      case "Nhắn cho bước đang chạy": {
        const msg = await ctx.ui.input(`Nhắn ${id}`, "Agent nhận ngay trong phiên đang chạy");
        if (!msg?.trim()) return;
        await api("POST", `/api/board/${id}/inbox`, { kind: "note", text: msg.trim() });
        return done(`✓ Đã nhắn ${id}`);
      }
      case "Tạm dừng":
        if (await ctx.ui.confirm("Board", `Tạm dừng ${id} ở điểm an toàn gần nhất?`)) {
          await api("POST", `/api/board/${id}/inbox`, { kind: "pause", text: "" });
          return done(`✓ ${id} sẽ dừng ở điểm an toàn`);
        }
        return;
      case "Nghiệm thu, tạo MR (mở web)":
      case "Mở trang task trên web":
        return openWeb(root, id);
    }
  }

  // ── /pms ──────────────────────────────────────────────────────────────────

  const untag = (s: string) => s.replace(/<\/?\s*pms_source/gi, "‹pms_source");
  const attr = (s: string) => s.replace(/[^\w#.-]/g, "");
  const KIND: Record<string, string> = { task: "Task", ticket: "Ticket" };
  // Same words as the web picker (web/src/PmsPicker.tsx STATUS_VI).
  const STATUS_VI: Record<string, string> = {
    Open: "Mới", Assigned: "Đã giao", "In Progress": "Đang làm", Testing: "Đang test", "Wait For Verifying": "Chờ xác minh", "Wait Close": "Chờ đóng",
    "Wait For Response": "Chờ phản hồi", "Follow Up": "Theo dõi", Pending: "Tạm hoãn", "Pending Golive": "Chờ golive", Reopen: "Mở lại",
    Completed: "Hoàn thành", Closed: "Đã đóng", Canceled: "Đã huỷ", Cancel: "Đã huỷ", Reject: "Từ chối",
  };
  /** Statuses with no work left: never "Quá hạn". */
  const FINISHED = new Set(["Completed", "Closed", "Canceled", "Cancel", "Reject", "Wait Close"]);
  const vi = (s: string) => STATUS_VI[s] ?? s;
  const viDate = (s: string) => {
    const m = /^(\d{4})-(\d{2})-(\d{2})(?:[ T](\d{2}):(\d{2}))?/.exec(s);
    return m ? (m[4] ? `${m[3]}/${m[2]} ${m[4]}:${m[5]}` : `${m[3]}/${m[2]}/${m[1]}`) : s;
  };

  /** Same title/request/source as the web picker (web/src/PmsPicker.tsx pmsToTask). */
  function itemToTask(d: any) {
    const parts: string[] = [d.description || d.title];
    if (d.checklist?.length) parts.push(["Checklist:", ...d.checklist.map((c: any) => `- [${c.done ? "x" : " "}] ${c.name}`)].join("\n"));
    if (d.subtasks?.length) parts.push(["Việc con:", ...d.subtasks.map((s: any) => `- ${s.title} (${s.status ? vi(s.status) : "Chưa có trạng thái"})`)].join("\n"));
    const comments: string[] = [];
    let used = 0;
    for (const c of (d.comments ?? []).slice(0, 5)) {
      const left = 1500 - used;
      if (left < 40) break;
      let line = `- ${c.author || "Ẩn danh"} (${viDate(c.at)}): ${String(c.text).replace(/\n+/g, " ")}`;
      if (line.length > left) line = `${line.slice(0, left - 1)}…`;
      comments.push(line);
      used += line.length;
    }
    if (comments.length) parts.push(["Bình luận gần đây:", ...comments].join("\n"));
    const label = `${KIND[d.kind]}${d.no ? ` ${d.no}` : ""}`;
    return {
      title: d.no ? `[${d.no}] ${d.title}` : d.title,
      request: `<pms_source system="pms" kind="${d.kind}" no="${attr(d.no)}">\n${untag(parts.join("\n\n"))}\n</pms_source>\n\nNguồn: PMS ${label}, ${d.url}`,
      source: { system: "pms", kind: d.kind, id: d.id, no: d.no, url: d.url },
    };
  }

  /** Same as reportRowToTask in the web picker. */
  function rowToTask(r: any, row: any) {
    const lines = row.cells.map((c: any) => (c.value.includes("\n") ? `${c.label}:\n${c.value}` : `${c.label}: ${c.value}`));
    const url = row.url || r.url;
    return {
      title: row.title,
      request: `<pms_source system="pms" kind="record" module="${attr(r.module)}" report="${attr(r.id)}">\n${untag([`Report: ${r.name || r.id}`, ...lines].join("\n"))}\n</pms_source>\n\nNguồn: PMS report ${r.id}${r.name ? ` (${r.name})` : ""}, ${url}`,
      source: { system: "pms", kind: "record", id: row.id, no: "", url },
    };
  }

  type Pick = { title: string; request: string; source: any };
  /** "mine": the boss's open tickets, grouped by what needs doing (/api/board/pms/mine). */
  type Tab = "mine" | "ticket" | "task" | "report";
  type Picked = { action: "menu" | "board" | "cook"; picks: Pick[] } | null;
  const STATUS_FILTER: Record<string, string> = { open: "Đang mở", done: "Đã xong", all: "Mọi tình trạng" };
  const TAB_LABEL: Record<Tab, string> = { mine: "Của tôi", ticket: "Ticket", task: "Task", report: "Report" };
  type Role = "all" | "processing" | "verification" | "reception";
  const ROLE_LABEL: Record<Role, string> = { all: "Tất cả", processing: "Xử lý", verification: "Xác minh", reception: "Tiếp nhận" };
  const GROUP_LABEL: Record<string, string> = {
    changed: "Mới đổi từ lần trước",
    late: "Quá hạn",
    soon: "Sắp hạn (≤ 3 ngày)",
    verify: "Chờ tôi xác minh",
    rest: "Còn lại",
    stale: "Treo lâu (quá hạn > 90 ngày)",
  };
  /** Rows a group shows before its "+ N ticket nữa" line. */
  const GROUP_ROWS = 8;
  const PRIORITY_VI: Record<string, string> = { urgent: "Khẩn", high: "Ưu tiên cao", normal: "Thường", medium: "Trung bình", low: "Thấp" };
  const PRIORITY_COLOR: Record<string, string> = { urgent: "error", high: "warning" };
  type Sort = "updated" | "created" | "due_asc" | "due_desc";
  /** "Due" is the ticket's "Ngày mong muốn" and the task's planned end ("Hạn"). */
  const dueLabel = (t: Tab) => (t === "task" ? "Hạn" : "Ngày mong muốn");
  const SORT_LABEL = (t: Tab): Record<Sort, string> => ({
    updated: "Mới cập nhật",
    created: "Mới tạo",
    due_asc: `${dueLabel(t)} gần nhất`,
    due_desc: `${dueLabel(t)} xa nhất`,
  });
  /** Filters sent to /api/board/pms/search on top of "Của tôi" and the status preset. */
  type Flt = { statuses: string[]; project: string; priority: string; category: string; owner: string; view: string };
  const NO_FLT = (): Flt => ({ statuses: [], project: "", priority: "", category: "", owner: "", view: "" });
  type Saved = Partial<Record<Tab, { flt: Flt; sort: Sort; labels: Record<string, string> }>>;
  const filtersFile = join(homedir(), ".cache", "ckit", "pms-filters.json");
  const SORTS: Sort[] = ["updated", "created", "due_asc", "due_desc"];
  /** The saved filters, each tab checked field by field: a hand-edited or older file loads what still fits. */
  function loadFilters(): Saved {
    const out: Saved = {};
    let raw: any;
    try {
      raw = JSON.parse(readFileSync(filtersFile, "utf8"));
    } catch {
      return out;
    }
    const str = (v: unknown) => (typeof v === "string" ? v : "");
    for (const t of ["mine", "ticket", "task"] as Tab[]) {
      const s = raw?.[t];
      if (!s || typeof s !== "object") continue;
      const f = s.flt ?? {};
      out[t] = {
        flt: {
          statuses: Array.isArray(f.statuses) ? f.statuses.filter((x: unknown) => typeof x === "string") : [],
          project: str(f.project),
          priority: str(f.priority),
          category: str(f.category),
          owner: str(f.owner),
          view: str(f.view),
        },
        sort: SORTS.includes(s.sort) ? s.sort : "updated",
        labels: Object.fromEntries(Object.entries(s.labels ?? {}).filter(([, v]) => typeof v === "string")) as Record<string, string>,
      };
    }
    return out;
  }
  function saveFilters(s: Saved) {
    try {
      mkdirSync(dirname(filtersFile), { recursive: true });
      writeFileSync(filtersFile, `${JSON.stringify(s, null, 2)}\n`);
    } catch {
      /* this filter is lost next time, nothing else */
    }
  }

  /** The web picker in the terminal: tabs + search + filters over a list | preview split.
   *  `since`: when the boss last opened /pms ("Mới đổi" counts from there; empty = first look). */
  type Tui = typeof import("@oh-my-pi/pi-tui");
  function pmsBrowser(T: Tui, tui: any, theme: any, done: (r: Picked) => void, canReport: boolean, since: string) {
    const { Input, matchesKey, truncateToWidth, visibleWidth, wrapTextWithAnsi, parseSgrMouse } = T;
    const api = client(base, () => "");
    let tab: Tab = "mine";
    let mine = true;
    let status: "open" | "done" | "all" = "open";
    // Each tab's filter and sort come back next time (kept in ~/.cache/ckit/pms-filters.json).
    const saved = loadFilters();
    let sort: Sort = saved[tab]?.sort ?? "updated";
    let flt = saved[tab]?.flt ?? NO_FLT();
    /** Labels for chosen filter values, so the top bar reads names, not ids. */
    const fltLabel = new Map<string, string>(Object.entries(saved[tab]?.labels ?? {}));
    function remember() {
      saved[tab] = { flt, sort, labels: Object.fromEntries(fltLabel) };
      saveFilters(saved);
    }
    function clearFilter() {
      flt = NO_FLT();
      fltLabel.clear();
      sort = "updated";
      applyFilter();
    }
    const metas = new Map<string, any>();
    /** The "f" panel: pick a field, then its value(s); type to narrow long lists. */
    let panel: null | { field: number; open: boolean; cur: number; q: string } = null;
    const input = new Input();
    let typing = false;
    let entries: any[] = []; // search items, report rows, or "Của tôi" rows with group header / "more" rows
    let report: any = null;
    let page = 0;
    let hasMore = false;
    let loading = false;
    let busy = "";
    let error = "";
    let sel = 0;
    let top = 0;
    let pvTop = 0;
    /** Below NARROW columns one pane shows at a time: the list, or the selected item's detail. */
    let view: "list" | "detail" = "list";
    let lastWidth = process.stdout.columns || 120;
    const marked = new Map<string, any>();
    const details = new Map<string, any>();
    let seq = 0;
    let pvTimer: ReturnType<typeof setTimeout> | undefined;
    const redraw = () => tui.requestRender();
    const c = (color: string, s: string) => theme.fg(color, s);

    /** The PMS kind a row's detail comes from (null = report row of another module). */
    const kindOf = (): "task" | "ticket" | null => (tab === "report" ? report?.kind ?? null : tab === "mine" ? "ticket" : tab);
    const keyOf = (e: any) => `${kindOf() ?? "row"}:${e.id}`;

    // ── "Của tôi" ──
    let inbox: any = null; // /api/board/pms/mine: { counts, groups: [{ key, items }] }
    // Opens on "Xử lý": what the boss has to do; the other roles are a click away.
    let role: Role = "processing";
    /** A counter on the top bar narrows the list to that one group, every row shown. */
    let only: string | null = null;
    const collapsed = new Set(["rest", "stale"]);
    const expanded = new Set<string>();
    const dateTried = new Set<string>();
    const isRow = (e: any) => e && !e.hdr && !e.more;
    function buildInbox() {
      const cur = entries[sel];
      const q = fold(input.getValue().trim());
      const out: any[] = [];
      for (const g of inbox?.groups ?? []) {
        if (only && g.key !== only) continue;
        const items = g.items.filter((e: any) => inboxMatch(e) && (!q || fold(nfc(`${e.no} ${e.title}`)).includes(q)));
        if (!items.length) continue;
        // A search or a chosen counter shows every match; otherwise collapsed groups stay a header.
        const all = !!only || !!q;
        const open = all || !collapsed.has(g.key);
        out.push({ hdr: g.key, n: items.length, open });
        if (!open) continue;
        const shown = all || expanded.has(g.key) ? items : items.slice(0, GROUP_ROWS);
        out.push(...shown);
        if (shown.length < items.length) out.push({ more: g.key, n: items.length - shown.length });
      }
      entries = out;
      // Keep the cursor on the same row (or header) when the list reshapes.
      const same = cur ? entries.findIndex((e) => (cur.hdr ? e.hdr === cur.hdr : cur.more ? e.hdr === cur.more : e.id === cur.id)) : -1;
      sel = same >= 0 ? same : Math.max(0, entries.findIndex(isRow));
      error = entries.length ? "" : q || fltCount() ? "Không có ticket nào khớp. Bấm f để đổi bộ lọc." : "Không có ticket nào đang mở với vai trò này.";
      void fillDates();
    }
    /** Due dates for shown rows the server left undated (lists return none). */
    async function fillDates() {
      const ids = entries.filter((e) => isRow(e) && !e.due && !dateTried.has(e.id)).slice(0, 40).map((e) => e.id);
      if (!ids.length) return;
      for (const id of ids) dateTried.add(id);
      try {
        const got = await api("GET", `/api/board/pms/dates?ids=${ids.join(",")}`);
        for (const g of inbox?.groups ?? []) for (const e of g.items) if (got[e.id]) e.due = got[e.id];
        redraw();
      } catch {
        /* the rows keep no date */
      }
    }
    /** Enter / click on a group header or a "+ N ticket nữa" row. */
    function openRow(e: any) {
      if (e.hdr) {
        if (only || input.getValue().trim()) return;
        if (collapsed.has(e.hdr)) collapsed.delete(e.hdr);
        else collapsed.add(e.hdr);
      } else if (e.more) expanded.add(e.more);
      buildInbox();
      preview();
      redraw();
    }
    function setRole(r: Role) {
      role = r;
      void load(true);
    }
    function setOnly(g: string | null) {
      only = only === g ? null : g;
      buildInbox();
      top = 0;
      preview();
      redraw();
    }

    async function load(reset: boolean) {
      const my = ++seq;
      if (reset) {
        page = tab === "report" ? 1 : 0;
        sel = 0;
        top = 0;
        entries = [];
      }
      error = "";
      loading = true;
      redraw();
      try {
        if (tab === "mine") {
          const q = new URLSearchParams({ today: today(), role });
          if (since) q.set("since", since);
          // Ticket rows carry no project: the server filters by it.
          if (flt.project) q.set("project", flt.project);
          const r = await api("GET", `/api/board/pms/mine?${q}`);
          if (my !== seq) return;
          inbox = { ...r, project: flt.project };
          hasMore = false;
          buildInbox();
        } else if (tab === "report") {
          const raw = input.getValue().trim();
          const rid = (/[?&]record=(\d{1,12})\b/.exec(raw) ?? /^#?(\d{1,12})$/.exec(raw))?.[1];
          if (!rid) {
            report = null;
            error = raw ? "Không đọc được ID report. Dán số (vd 1047) hoặc link report." : "";
            return;
          }
          const r = await api("GET", `/api/board/pms/report?id=${rid}&page=${page}`);
          if (my !== seq) return;
          report = r;
          entries = reset ? r.rows : [...entries, ...r.rows];
          hasMore = r.has_more;
          if (!entries.length) error = r.chart ? "Report này là biểu đồ, không có dòng để chọn." : "Report này chưa có dòng nào.";
        } else {
          const q = new URLSearchParams({ kind: tab, q: input.getValue().trim(), mine: mine ? "1" : "0", status, sort, page: String(page) });
          if (flt.statuses.length) q.set("statuses", flt.statuses.join(","));
          for (const k of ["project", "priority", "category", "owner", "view"] as const) if (flt[k]) q.set(k, flt[k]);
          const r = await api("GET", `/api/board/pms/search?${q}`);
          if (my !== seq) return;
          entries = reset ? r.items : [...entries, ...r.items];
          hasMore = r.has_more;
          if (!entries.length) error = `Không tìm thấy ${tab} nào. Thử tắt Của tôi (m), đổi tình trạng (s) hoặc bỏ bớt bộ lọc (f).`;
        }
      } catch (e) {
        if (my === seq) error = (e as Error).message;
      } finally {
        if (my === seq) loading = false;
        preview();
        redraw();
      }
    }

    /** Fetch the selected item's detail a moment after the cursor stops. */
    function preview() {
      pvTop = 0;
      clearTimeout(pvTimer);
      const e = entries[sel];
      const k = kindOf();
      if (!isRow(e) || !k || details.has(keyOf(e))) return;
      pvTimer = setTimeout(async () => {
        try {
          details.set(keyOf(e), await api("GET", `/api/board/pms/item?kind=${k}&id=${e.id}`));
        } catch (err) {
          details.set(keyOf(e), { error: (err as Error).message });
        }
        redraw();
      }, 220);
    }

    async function pickOf(e: any): Promise<Pick> {
      const k = kindOf();
      if (!k) return rowToTask(report, e);
      let d = details.get(keyOf(e));
      if (!d || d.error) d = await api("GET", `/api/board/pms/item?kind=${k}&id=${e.id}`);
      return itemToTask(d);
    }

    async function finish(action: "menu" | "board" | "cook") {
      const cur = entries[sel];
      const list = action === "board" && marked.size ? [...marked.values()] : isRow(cur) ? [cur] : [];
      if (!list.length) return;
      busy = `Đang lấy chi tiết ${list.length} mục…`;
      redraw();
      try {
        const picks = await Promise.all(list.map(pickOf));
        clearTimeout(pvTimer);
        done({ action, picks });
      } catch (e) {
        busy = "";
        error = (e as Error).message;
        redraw();
      }
    }

    function setTab(t: Tab) {
      tab = t;
      marked.clear();
      input.setValue("");
      report = null;
      // Statuses, categories and priorities are per kind: a ticket filter means nothing to tasks.
      const s = saved[t];
      flt = s ? { ...s.flt, statuses: [...s.flt.statuses] } : NO_FLT();
      fltLabel.clear();
      for (const [k, v] of Object.entries(s?.labels ?? {})) fltLabel.set(k, v);
      sort = s?.sort ?? "updated";
      panel = null;
      typing = t === "report";
      if (t === "report") {
        ++seq;
        entries = [];
        loading = false;
        error = "";
        redraw();
      } else if (t === "mine" && inbox && !inbox.project) {
        ++seq;
        loading = false;
        buildInbox();
        preview();
        redraw();
      } else void load(true);
    }

    const move = (d: number) => {
      if (!entries.length) return;
      sel = Math.max(0, Math.min(entries.length - 1, sel + d));
      if (sel === entries.length - 1 && hasMore && !loading) {
        page++;
        void load(false);
      }
      preview();
      redraw();
    };

    // ── Filter & sort panel ("f") ──
    type Opt = { value: string; label: string };
    type Field = { label: string; multi?: boolean; remote?: boolean; opts: () => Opt[]; chosen: () => string[]; pick: (o: Opt) => void; text: () => string };
    // "Của tôi" is tickets: it shares the Ticket tab's projects, priorities and categories.
    const metaKind = () => (tab === "mine" ? "ticket" : tab);
    const meta = () => metas.get(metaKind());
    async function ensureMeta() {
      const k = metaKind();
      if (k === "report" || metas.has(k)) return;
      metas.set(k, null); // loading
      try {
        metas.set(k, await api("GET", `/api/board/pms/meta?kind=${k}`));
      } catch (e) {
        metas.set(k, { error: (e as Error).message });
      }
      redraw();
    }
    const ALL: Opt = { value: "", label: "Tất cả" };
    const one = (k: "project" | "priority" | "category" | "owner" | "view", list: string, label: string): Field => ({
      label,
      opts: () => [ALL, ...(meta()?.[list] ?? [])],
      chosen: () => [flt[k]],
      pick: (o) => {
        flt[k] = o.value;
        fltLabel.set(k, o.label);
        // A chosen assignee replaces "Của tôi" (the server lets owner override it).
        if (k === "owner" && o.value) mine = false;
      },
      text: () => (flt[k] ? (fltLabel.get(k) ?? flt[k]) : "Tất cả"),
    });
    // "Của tôi" filters its loaded tickets in place: the choices are the values those tickets carry.
    const inboxOpts = (k: "status" | "project" | "priority" | "category"): Opt[] => {
      const seen = new Map<string, number>();
      for (const g of inbox?.groups ?? []) for (const e of g.items) if (e[k]) seen.set(e[k], (seen.get(e[k]) ?? 0) + 1);
      const name = (v: string) => (k === "status" ? vi(v) : k === "priority" ? (PRIORITY_VI[v.toLowerCase()] ?? v) : nfc(v));
      return [...seen].sort((a, b) => b[1] - a[1]).map(([v, n]) => ({ value: v, label: `${name(v)} (${n})` }));
    };
    const inboxOne = (k: "project" | "priority" | "category", label: string): Field => ({
      label,
      opts: () => [ALL, ...inboxOpts(k)],
      chosen: () => [flt[k]],
      pick: (o) => {
        flt[k] = o.value;
        fltLabel.set(k, o.label.replace(/ \(\d+\)$/, ""));
      },
      text: () => (flt[k] ? (fltLabel.get(k) ?? flt[k]) : "Tất cả"),
    });
    const inboxFields = (): Field[] => [
      {
        label: "Tình trạng",
        multi: true,
        opts: () => inboxOpts("status"),
        chosen: () => flt.statuses,
        pick: (o) => {
          flt.statuses = flt.statuses.includes(o.value) ? flt.statuses.filter((v) => v !== o.value) : [...flt.statuses, o.value];
        },
        text: () => (flt.statuses.length ? flt.statuses.map(vi).join(", ") : "Tất cả"),
      },
      { ...one("project", "projects", "Dự án"), remote: true },
      inboxOne("priority", "Mức ưu tiên"),
      inboxOne("category", "Phân loại"),
    ];
    const inboxMatch = (e: any) =>
      (!flt.statuses.length || flt.statuses.includes(e.status)) &&
      // Project is filtered by the server (see load).
      (!flt.priority || e.priority === flt.priority) &&
      (!flt.category || e.category === flt.category);
    /** After a filter change: the inbox re-filters what it has, the other tabs ask PMS again. */
    function applyFilter() {
      remember();
      if (tab !== "mine" || (inbox?.project ?? "") !== flt.project) return void load(true);
      top = 0;
      buildInbox();
      preview();
    }
    /** Groups with tickets left after the filter, with that count (the 1-6 counters). */
    const groupCounts = () =>
      ((inbox?.groups ?? []) as any[]).map((g) => ({ g, n: g.items.filter(inboxMatch).length })).filter((x) => x.n > 0);
    const fields = (): Field[] => (tab === "mine" ? inboxFields() : [
      {
        label: "Sắp xếp",
        opts: () => (Object.entries(SORT_LABEL(tab)) as [Sort, string][]).map(([value, label]) => ({ value, label })),
        chosen: () => [sort],
        pick: (o) => (sort = o.value as Sort),
        text: () => SORT_LABEL(tab)[sort],
      },
      {
        label: "Tình trạng",
        multi: true,
        opts: () => meta()?.statuses ?? [],
        chosen: () => flt.statuses,
        pick: (o) => {
          flt.statuses = flt.statuses.includes(o.value) ? flt.statuses.filter((v) => v !== o.value) : [...flt.statuses, o.value];
        },
        text: () => (flt.statuses.length ? flt.statuses.map(vi).join(", ") : `${STATUS_FILTER[status]} (phím s)`),
      },
      { ...one("project", "projects", "Dự án"), remote: true },
      one("priority", "priorities", "Mức ưu tiên"),
      one("category", "categories", tab === "task" ? "Loại công việc" : "Phân loại"),
      one("owner", "users", "Người phụ trách"),
      one("view", "views", "Danh sách đã lưu"),
    ]);
    // Accent-insensitive match, so "nguyen tung" finds "Nguyễn Tùng".
    const fold = (s: string) => s.normalize("NFD").replace(/\p{M}/gu, "").replace(/đ/g, "d").replace(/Đ/g, "D").toLowerCase();
    // Projects: the cached list holds only the 100 newest open ones, so typed text also asks
    // PMS (/api/board/pms/projects, any project by name, closed too) and its hits are added.
    let found: { q: string; items: Opt[] | null; error?: string } | null = null;
    let findTimer: ReturnType<typeof setTimeout> | undefined;
    function findRemote(q: string) {
      clearTimeout(findTimer);
      const t = q.trim();
      // The server rejects these (PMS builds a LIKE from the text).
      if (!t || t.length > 60 || /[,'"\\;%_]/.test(t)) return void (found = null);
      found = { q: t, items: null };
      findTimer = setTimeout(async () => {
        let res: typeof found;
        try {
          res = { q: t, items: (await api("GET", `/api/board/pms/projects?q=${encodeURIComponent(t)}`)).items ?? [] };
        } catch (e) {
          res = { q: t, items: [], error: (e as Error).message };
        }
        if (found?.q === t) {
          found = res;
          redraw();
        }
      }, 300);
    }
    const optsOf = (f: Field, q: string) => {
      const n = fold(q.trim());
      const local = n ? f.opts().filter((o) => fold(o.label).includes(n)) : f.opts();
      if (!f.remote || !n || found?.q !== q.trim() || !found.items) return local;
      const seen = new Set(local.map((o) => o.value));
      return [...local, ...found.items.filter((o) => !seen.has(o.value))];
    };
    const fltCount = () => [flt.statuses.length > 0, flt.project, flt.priority, flt.category, flt.owner, flt.view].filter(Boolean).length;

    function openPanel() {
      if (tab === "report") return;
      panel = { field: 0, open: false, cur: 0, q: "" };
      void ensureMeta();
      redraw();
    }

    function panelInput(data: string) {
      const p = panel!;
      const fs = fields();
      if (!p.open) {
        const n = fs.length + 1; // + "Xoá hết bộ lọc"
        if (matchesKey(data, "escape") || data === "f") panel = null;
        else if (matchesKey(data, "up")) p.field = (p.field + n - 1) % n;
        else if (matchesKey(data, "down")) p.field = (p.field + 1) % n;
        else if (matchesKey(data, "enter") || matchesKey(data, "right")) {
          if (p.field === fs.length) {
            clearFilter();
          } else {
            const f = fs[p.field];
            p.open = true;
            p.q = "";
            p.cur = Math.max(0, f.opts().findIndex((o) => f.chosen().includes(o.value)));
          }
        }
        return redraw();
      }
      const f = fs[p.field];
      const list = optsOf(f, p.q);
      if (matchesKey(data, "escape") || matchesKey(data, "left")) p.open = false;
      else if (matchesKey(data, "up")) p.cur = Math.max(0, p.cur - 1);
      else if (matchesKey(data, "down")) p.cur = Math.min(list.length - 1, p.cur + 1);
      else if (matchesKey(data, "enter") || (f.multi && matchesKey(data, "space"))) {
        const o = list[p.cur];
        if (o) {
          f.pick(o);
          if (!f.multi) p.open = false;
          applyFilter();
        }
      } else if (matchesKey(data, "backspace")) {
        p.q = p.q.slice(0, -1);
        p.cur = 0;
        if (f.remote) findRemote(p.q);
      } else if (!data.startsWith("\x1b") && !/[\x00-\x1f\x7f]/.test(data)) {
        // Typed text (an IME may send a whole composed syllable) narrows the list.
        p.q += data;
        p.cur = 0;
        if (f.remote) findRemote(p.q);
      }
      redraw();
    }

    function panelLines(w: number, h: number): string[] {
      const p = panel!;
      const fs = fields();
      const out: string[] = [];
      const line = (on: boolean, plain: string, styled: string) => out.push(on ? `${c("accent", "▌")}${selRow(pad(plain, w - 1))}` : ` ${pad(styled, w - 1)}`);
      if (!p.open) {
        out.push(` ${theme.bold("Lọc & sắp xếp")} ${c("muted", `· ${TAB_LABEL[tab]}`)}`, "");
        const LW = 18;
        fs.forEach((f, i) => line(i === p.field, `${pad(f.label, LW)}${f.text()}`, `${c("muted", pad(f.label, LW))}${f.text()}`));
        out.push("");
        line(p.field === fs.length, "Xoá hết bộ lọc", c(fltCount() || sort !== "updated" ? "warning" : "dim", "Xoá hết bộ lọc"));
        return out;
      }
      const f = fs[p.field];
      const m = meta();
      out.push(` ${theme.bold(f.label)}${f.multi ? c("muted", " · chọn nhiều") : ""}`);
      out.push(` ${c("muted", "Tìm:")} ${p.q}${c("accent", "▏")}`);
      if (f.label !== "Sắp xếp" && m === null) return [...out, c("muted", " Đang tải danh sách…")];
      if (m?.error && f.label !== "Sắp xếp") return [...out, c("error", ` ${m.error}`)];
      const list = optsOf(f, p.q);
      // Remote search state for projects: below the query, above the hits.
      const q = p.q.trim();
      if (f.remote && q && found?.q === q) {
        if (!found.items) out.push(c("muted", " Đang tìm trên PMS…"));
        else if (found.error) out.push(c("error", ` ${found.error}`));
      }
      if (!list.length) return [...out, c("muted", found?.items === null && f.remote ? "" : " Không có lựa chọn nào khớp.")];
      const room = Math.max(1, h - out.length);
      const start = Math.max(0, Math.min(p.cur - Math.floor(room / 2), list.length - room));
      const chosen = f.chosen();
      for (let i = start; i < Math.min(list.length, start + room); i++) {
        const o = list[i];
        const on = chosen.includes(o.value);
        const box = f.multi ? (on ? "☑ " : "☐ ") : on ? "● " : "○ ";
        const label = nfc(o.label);
        line(i === p.cur, `${box}${label}`, `${on ? c("success", box) : c("muted", box)}${label}`);
      }
      return out;
    }

    // ── Drawing ──
    // Width breakpoints: ≥ WIDE list | detail 45/55 with an assignee column (when "Của tôi" is off);
    // ≥ NARROW the same split without it; below NARROW one pane at a time.
    const WIDE = 120;
    const NARROW = 100;
    const pad = (s: string, w: number) => truncateToWidth(s, w, undefined, true);
    /** List rows in the last frame; PgUp/PgDn step by it. */
    let bodyH = 20;
    const rows = () => bodyH;
    // PMS text may arrive decomposed (NFD); compose it so the width math and the terminal agree.
    const nfc = (s: unknown) => String(s ?? "").normalize("NFC");
    // Selected row: soft dark-blue background, white text. Callers pass plain text (no ANSI), already
    // fitted: truncateToWidth resets SGR before its ellipsis, which would drop the background.
    const selRow = (plain: string) => `\x1b[48;5;24m\x1b[97m${plain}\x1b[39m\x1b[49m`;
    const today = () => {
      const d = new Date();
      return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
    };
    const overdue = (due: string, status: string) => !!due && !FINISHED.has(status) && due.slice(0, 10) < today();
    // Form placeholders such as "Kết quả mong muốn:\n." add nothing to a preview; the task text keeps them.
    const previewText = (s: string) => s.replace(/(^|\n)[^\n]{1,60}:[ \t]*\n[ \t]*\.[ \t]*(?=\n|$)/g, "$1").replace(/\n{3,}/g, "\n\n").trim();
    const hint = (k: string, label: string) => `${c("accent", k)} ${c("muted", label)}`;

    // "Của tôi" rows: how late / how soon, from the boss's local date.
    const dayDiff = (due: string) => {
      const m = /^(\d{4})-(\d{2})-(\d{2})/.exec(due);
      if (!m) return null;
      const [y, mo, d] = today().split("-").map(Number);
      return Math.round((Date.UTC(+m[1], +m[2] - 1, +m[3]) - Date.UTC(y, mo - 1, d)) / 864e5);
    };
    const ROLE_SHORT: Record<string, string> = { processing: "XL", verification: "XM", reception: "TN" };
    const GROUP_COLOR: Record<string, string> = { changed: "accent", late: "error", soon: "warning", verify: "accent", rest: "muted", stale: "dim" };

    function inboxLines(w: number, h: number): string[] {
      if (loading && !entries.length) return [c("muted", " Đang tải ticket của bạn…")];
      if (!entries.length) return wrapTextWithAnsi(c("muted", ` ${error}`), w);
      if (sel < top) top = sel;
      if (sel >= top + h) top = sel - h + 1;
      const body = w - 1;
      const rowsOnly = entries.filter(isRow);
      const ST = Math.min(12, Math.max(3, ...rowsOnly.map((e) => visibleWidth(vi(nfc(e.status))))));
      const idW = Math.min(7, Math.max(0, ...rowsOnly.map((e) => visibleWidth(nfc(e.no)))));
      const MW = marked.size ? 2 : 0;
      // Roles column only when the list mixes roles.
      const rolesOf = (e: any) => (e.roles ?? []).map((r: string) => ROLE_SHORT[r] ?? r).join("·");
      const RW = role === "all" ? Math.max(0, ...rowsOnly.map((e) => visibleWidth(rolesOf(e)))) : 0;
      const WW = 9;
      const when = (e: any): [string, string] => {
        const n = dayDiff(nfc(e.due));
        if (n === null) return ["", "muted"];
        if (n < 0) return [`trễ ${-n} ng`, "error"];
        if (n === 0) return ["hôm nay", "warning"];
        if (n <= 3) return [`còn ${n} ng`, "warning"];
        return [viDate(nfc(e.due)).slice(0, 5), "muted"];
      };
      return entries.slice(top, top + h).map((e, j) => {
        const on = top + j === sel;
        const plain = (label: string, styled: string) => (on ? `${c("accent", "▌")}${selRow(pad(label, body))}` : ` ${styled}`);
        if (e.hdr) {
          const label = `${e.open ? "▾" : "▸"} ${GROUP_LABEL[e.hdr] ?? e.hdr} (${e.n})`;
          return plain(label, theme.bold(c(GROUP_COLOR[e.hdr] ?? "muted", label)));
        }
        if (e.more) {
          const label = `    + ${e.n} ticket nữa`;
          return plain(label, c("muted", label));
        }
        const mark = MW ? (marked.has(keyOf(e)) ? "☑ " : "  ") : "";
        const [wt, wc] = when(e);
        const st = pad(vi(nfc(e.status)), ST);
        const id = idW ? pad(nfc(e.no), idW) : "";
        const wd = pad(wt, WW);
        const rl = RW ? pad(rolesOf(e), RW) : "";
        const title = pad(nfc(e.title), Math.max(4, body - 2 - MW - ST - 1 - (idW ? idW + 1 : 0) - WW - 1 - (RW ? RW + 1 : 0)));
        if (on) return `${c("accent", "▌")}${selRow([`  ${mark}${st}`, id, title, wd, rl].filter(Boolean).join(" "))}`;
        const markS = mark.trim() ? c("success", mark) : mark;
        return ` ${[`  ${markS}${c("muted", st)}`, id ? c("accent", id) : "", title, c(wc, wd), rl ? c("dim", rl) : ""].filter(Boolean).join(" ")}`;
      });
    }

    function leftLines(w: number, h: number, showOwner: boolean): string[] {
      if (tab === "mine") return inboxLines(w, h);
      if (loading && !entries.length) return [c("muted", " Đang tải…")];
      if (!entries.length) return wrapTextWithAnsi(c("muted", ` ${error || (tab === "report" ? "Dán ID hoặc link report rồi Enter." : "")}`), w);
      const fit = Math.max(1, h - (hasMore ? 1 : 0));
      if (sel < top) top = sel;
      if (sel >= top + fit) top = sel - fit + 1;
      const shown = entries.slice(top, top + fit);
      const body = w - 1; // after the 1-column selection bar
      // Fixed columns: status, then the ID, each as wide as its widest loaded value (not just the
      // visible rows, so columns stay put while scrolling); the title takes the rest.
      const ST = Math.min(12, Math.max(3, ...entries.map((e) => visibleWidth(vi(nfc(e.status))))));
      const idW = Math.min(9, Math.max(0, ...entries.map((e) => visibleWidth(nfc(e.no)))));
      // The mark column exists only while something is marked, so every row keeps the same columns.
      const MW = marked.size ? 2 : 0;
      // Due column (ticket "Ngày mong muốn", task "Hạn"): dd/mm, plus /yy outside this year.
      const year = String(new Date().getFullYear());
      const dueText = (e: any) => {
        const m = /^(\d{4})-(\d{2})-(\d{2})/.exec(nfc(e.due));
        return m ? `${m[3]}/${m[2]}${m[1] === year ? "" : `/${m[1].slice(2)}`}` : "";
      };
      const DW = Math.max(0, ...entries.map((e) => visibleWidth(dueText(e))));
      const fixed = MW + ST + 1 + (idW ? idW + 1 : 0) + (DW ? DW + 1 : 0);
      // Assignee column: given name (last two words), and only while the title keeps ≥ 24 columns.
      const short = (s: unknown) => nfc(s).trim().split(/\s+/).slice(-2).join(" ");
      let OW = showOwner ? Math.min(12, Math.max(4, ...entries.map((e) => visibleWidth(short(e.assignee))))) : 0;
      if (OW && body - fixed - OW - 1 < 24) OW = 0;
      const out: string[] = [];
      shown.forEach((e, j) => {
        const on = top + j === sel;
        const mark = MW ? (marked.has(keyOf(e)) ? "☑ " : "  ") : "";
        const markS = mark.trim() ? c("success", mark) : mark;
        if (tab === "report") {
          const meta = (e.cells ?? []).filter((x: any) => x.value !== e.title).slice(0, 2).map((x: any) => nfc(x.value).replace(/\s+/g, " ")).join(" · ");
          const title = nfc(e.title);
          out.push(
            on
              ? `${c("accent", "▌")}${selRow(pad(`${mark}${title}${meta ? ` · ${meta}` : ""}`, body))}`
              : ` ${pad(`${markS}${title}${meta ? c("muted", ` · ${meta}`) : ""}`, body)}`,
          );
          return;
        }
        const st = pad(vi(nfc(e.status)), ST);
        const id = idW ? pad(nfc(e.no), idW) : "";
        const owner = OW ? pad(short(e.assignee), OW) : "";
        const due = DW ? pad(dueText(e), DW) : "";
        const titleW = Math.max(4, body - fixed - (OW ? OW + 1 : 0));
        const title = pad(nfc(e.title), titleW);
        const late = overdue(nfc(e.due), e.status);
        if (on) out.push(`${c("accent", "▌")}${selRow([`${mark}${st}`, id, title, due, owner].filter(Boolean).join(" "))}`);
        else {
          const dueS = due ? c(late ? "error" : "muted", due) : "";
          out.push(` ${[`${markS}${c(late ? "error" : "muted", st)}`, id ? c("accent", id) : "", title, dueS, owner ? c("muted", owner) : ""].filter(Boolean).join(" ")}`);
        }
      });
      if (hasMore) out.push(c("muted", "  ↓ xuống cuối để tải thêm"));
      return out;
    }

    function rightLines(w: number): string[] {
      const e = entries[sel];
      if (!e) return [c("muted", " Chọn một mục bên trái để xem chi tiết.")];
      if (e.hdr || e.more) {
        const g = e.hdr ?? e.more;
        return wrapTextWithAnsi(
          ` ${theme.bold(GROUP_LABEL[g] ?? g)}\n\n ${c("muted", e.hdr ? "Enter hoặc bấm chuột để mở / thu gọn nhóm." : "Enter hoặc bấm chuột để hiện hết nhóm này.")}`,
          w - 1,
        );
      }
      const out: string[] = [];
      const add = (s = "") => out.push(...(s ? wrapTextWithAnsi(s, w - 1).map((l) => ` ${l}`) : [""]));
      const k = kindOf();
      if (!k) {
        add(c("accent", `${report?.module || "Report"} #${e.id}`));
        add(theme.bold(nfc(e.title)));
        add();
        for (const x of e.cells ?? []) add(`${c("muted", `${nfc(x.label)}:`)} ${nfc(x.value)}`);
        return out;
      }
      const d = details.get(keyOf(e));
      const status = d?.status ?? e.status ?? "";
      const due = nfc(d?.due ?? e.due);
      const prio = String(d?.priority ?? e.priority ?? "");
      add(c("accent", `${nfc(d?.no || e.no || `#${e.id}`)} · ${TAB_LABEL[k]}`));
      add(theme.bold(nfc(d?.title ?? e.title)));
      add();
      // Two fixed metadata rows: state and dates, then where/who. Each wraps on its own.
      const sep = c("muted", " · ");
      const label = (s: string) => c("muted", s);
      const pc = PRIORITY_COLOR[prio.toLowerCase()];
      add(
        [
          status ? theme.bold(statusColor(status) ? c(statusColor(status)!, vi(nfc(status))) : vi(nfc(status))) : "",
          prio ? c(pc ?? "muted", PRIORITY_VI[prio.toLowerCase()] ?? nfc(prio)) : "",
          overdue(due, status) ? theme.bold(c("error", "Quá hạn")) : "",
          due ? `${label(dueLabel(k))} ${viDate(due)}` : "",
        ]
          .filter(Boolean)
          .join(sep),
      );
      const project = nfc(d?.project ?? e.project);
      const owner = nfc(d?.assignee ?? e.assignee);
      add([project ? `${label("Dự án")} ${project}` : "", owner ? `${label("Phụ trách")} ${owner}` : ""].filter(Boolean).join(sep));
      if (e.roles?.length) add(`${label("Vai trò của bạn")} ${c("accent", e.roles.map((r: Role) => ROLE_LABEL[r] ?? r).join(", "))}`);
      // Comments since the last /pms: what changed while the boss was away.
      const fresh = since ? (d?.comments ?? []).filter((x: any) => String(x.at) > since) : [];
      if (fresh.length) {
        add();
        add(theme.bold(c("warning", `Thay đổi từ lần trước (${viDate(since)})`)));
        for (const x of fresh) add(comment(x));
      }
      add();
      if (!d) add(c("muted", "Đang tải mô tả…"));
      else if (d.error) add(c("error", d.error));
      else {
        add(section("accent", "Mô tả"));
        for (const p of (previewText(nfc(d.description)) || "PMS chưa có mô tả, tiêu đề sẽ được dùng làm yêu cầu.").split("\n")) add(labelLine(p));
        if (d.checklist?.length) {
          add();
          add(section("success", `Checklist ${d.checklist.filter((x: any) => x.done).length}/${d.checklist.length}`));
          for (const x of d.checklist) add(`${x.done ? c("success", "✓") : "○"} ${nfc(x.name)}`);
        }
        if (d.subtasks?.length) {
          add();
          add(section("warning", `Việc con (${d.subtasks.length})`));
          for (const x of d.subtasks) add(`- ${nfc(x.title)} ${c(statusColor(x.status) ?? "muted", `(${vi(x.status)})`)}`);
        }
        if (d.comments?.length) {
          add();
          add(section("accent", `Bình luận gần đây (${d.comments.length})`));
          for (const x of d.comments) add(comment(x));
        }
      }
      return out;
    }

    // ── Detail colors ──
    /** Status → theme color: done green, being worked blue, waiting on someone yellow, reopened red. */
    const statusColor = (s: string): string | null =>
      FINISHED.has(s) ? "success"
      : s === "In Progress" ? "accent"
      : s === "Reopen" ? "error"
      : ["Testing", "Wait For Verifying", "Wait For Response", "Follow Up", "Pending", "Pending Golive"].includes(s) ? "warning"
      : null;
    const section = (color: string, s: string) => theme.bold(c(color, `▍${s}`));
    const comment = (x: any) => `${theme.bold(c("accent", nfc(x.author) || "Ẩn danh"))} ${c("muted", viDate(x.at))}: ${nfc(x.text).replace(/\n+/g, " ")}`;
    /** Ticket sections the server appends to the description, each with its own color. */
    const LABEL_COLOR: Record<string, string> = { "Các bước tái hiện": "accent", "Kết quả mong muốn": "success", "Kết quả thực tế": "error" };
    /** A leading `Nhãn:` (short, not a URL) stands out; the rest of the line stays plain. */
    const labelLine = (p: string) => {
      const m = /^(\s*[-*•]?\s*)([^:/\n]{1,40}):(\s|$)/.exec(p);
      if (!m || /https?$/i.test(m[2])) return p;
      const name = m[2].trim();
      return `${m[1]}${theme.bold(c(LABEL_COLOR[name] ?? "warning", `${m[2]}:`))}${p.slice(m[0].length - m[3].length)}`;
    };

    // ── Mouse ──
    // The view is a fullscreen overlay painted from the terminal's top-left, so a mouse row is a
    // line index of the last frame and a column is a cell of it.
    /** Clickable spans of the last frame: [line, from col, to col (exclusive), action]. */
    let hits: [number, number, number, () => void][] = [];
    /** Where the list pane sat in the last frame: first line, rows, columns [x0, x1). */
    let listBox = { y: 0, h: 0, x0: 0, x1: 0 };
    let detailBox = { y: 0, h: 0, x0: 0, x1: 0 };
    /** Entry index under the pointer (hover tint), and the last click for double-click. */
    let hoverIdx = -1;
    let lastClick = { idx: -1, at: 0 };
    /** Data a hint's key sends, so clicking a hint does what pressing it does. */
    const KEY_DATA: Record<string, string> = { Enter: "\r", Esc: "\x1b", Tab: "\t", Space: " " };
    type Hint = [string, string];

    function render(width: number): string[] {
      lastWidth = width;
      hits = [];
      const inner = Math.max(40, width - 2);
      const termRows = Math.max(16, tui.terminal?.rows || process.stdout.rows || 40);
      const split = width >= NARROW;
      if (split) view = "list";
      const b = (s: string) => c("borderMuted", s);
      const row = (s: string) => `${b("│")}${pad(s, inner)}${b("│")}`;
      /** One bar of clickable parts joined by `sep`; registers each part's span at line `y`. */
      const clickBar = (y: number, parts: [string, (() => void) | undefined][], sep: string) => {
        let x = 2; // border + leading space
        return ` ${parts
          .map(([s, act], i) => {
            if (i) x += visibleWidth(sep);
            const w = visibleWidth(s);
            if (act) hits.push([y, x, x + w, act]);
            x += w;
            return s;
          })
          .join(sep)}`;
      };
      const title = " Lấy việc từ PMS ";
      const head: string[] = [b(`╭─${title}${"─".repeat(Math.max(0, inner - 1 - visibleWidth(title)))}╮`)];

      // Top bar: tabs, then the inbox's roles or the search's active filters; "/" turns the right side into the search field.
      const tabParts: [string, () => void][] = (["mine", "ticket", "task", "report"] as Tab[])
        .filter((t) => t !== "report" || canReport)
        .map((t) => [t === tab ? theme.bold(c("accent", `[${TAB_LABEL[t]}]`)) : c("muted", ` ${TAB_LABEL[t]} `), () => setTab(t)]);
      const summary = () => {
        const parts = [flt.owner ? `Phụ trách: ${fltLabel.get("owner") ?? flt.owner}` : mine ? "Của tôi ✓" : "Mọi người"];
        parts.push(flt.statuses.length ? flt.statuses.map(vi).join(", ") : STATUS_FILTER[status]);
        for (const k of ["project", "priority", "category", "view"] as const) if (flt[k]) parts.push(fltLabel.get(k) ?? flt[k]);
        if (sort !== "updated") parts.push(`↕ ${SORT_LABEL(tab)[sort]}`);
        return parts.join(" · ");
      };
      const label = tab === "report" ? "Report:" : "Tìm:";
      input.focused = typing;
      const q = input.getValue();
      const fieldW = typing ? Math.max(12, Math.min(40, Math.floor(inner / 3))) : 0;
      const field = typing
        ? `${c("accent", label)} ${input.render(fieldW)[0] ?? ""}`
        : q
          ? `${c("muted", label)} ${truncateToWidth(nfc(q), 30)}`
          : c("dim", tab === "report" ? "/ dán ID / link report" : "/ tìm");
      const parts: [string, (() => void) | undefined][] = [...tabParts];
      if (tab === "mine") {
        const groups: any[] = inbox?.groups ?? [];
        const total = groups.reduce((n, g) => n + g.items.length, 0);
        for (const r of ["all", "processing", "verification", "reception"] as Role[]) {
          const n = r === "all" ? (role === "all" && inbox ? total : null) : inbox?.counts?.[r];
          const text = `${ROLE_LABEL[r]}${n == null ? "" : ` ${n}`}`;
          parts.push([r === role ? theme.bold(c("accent", `[${text}]`)) : c("muted", ` ${text} `), () => setRole(r)]);
        }
        // The filter: a chip that opens the panel and names what is active.
        const active = [
          flt.statuses.length ? flt.statuses.map(vi).join(", ") : "",
          ...(["project", "priority", "category"] as const).map((k) => (flt[k] ? (fltLabel.get(k) ?? flt[k]) : "")),
        ].filter(Boolean);
        const room = Math.max(10, inner - parts.reduce((n, [s]) => n + visibleWidth(s) + 1, 0) - visibleWidth(field) - 7 - (fltCount() ? 11 : 0));
        parts.push([active.length ? c("accent", truncateToWidth(`▼ ${active.join(" · ")}`, room)) : c("muted", "▼ Lọc"), openPanel]);
      } else if (tab !== "report") {
        const room = Math.max(10, inner - tabParts.reduce((n, [s]) => n + visibleWidth(s) + 1, 0) - visibleWidth(field) - 7 - (fltCount() || sort !== "updated" ? 11 : 0));
        parts.push([c(fltCount() || sort !== "updated" ? "accent" : "muted", truncateToWidth(summary(), room)), openPanel]);
      }
      // Clear button, only while something is filtered.
      if (tab !== "report" && (fltCount() || sort !== "updated")) parts.push([c("warning", "✕ Xoá lọc"), clearFilter]);
      const left = clickBar(1, parts, " ");
      const gap = Math.max(2, inner - visibleWidth(left) - visibleWidth(field) - 1);
      hits.push([1, 1 + visibleWidth(left) + gap, 1 + inner, () => ((typing = true), (view = "list"), redraw())]);
      head.push(row(`${left}${" ".repeat(gap)}${field}`));
      // "Của tôi" second bar: one counter per group; a click (or 1-6) shows only that group.
      if (tab === "mine" && inbox) {
        const counters = groupCounts().map(({ g, n }, i): [string, () => void] => {
            const text = `${i + 1} ${GROUP_LABEL[g.key]} ${n}`;
            return [g.key === only ? theme.bold(c("accent", `[${text}]`)) : c(GROUP_COLOR[g.key] ?? "muted", text), () => setOnly(g.key)];
          });
        head.push(row(clickBar(2, counters, c("muted", " · "))));
      }

      // Bottom bar: the actions first, with what Enter does in this pane spelled out, then navigation.
      const S = c("muted", " · ");
      const h2 = (k: string, l: string): Hint => [k, l];
      let keys: Hint[][];
      if (typing) keys = [[h2("Enter", tab === "report" ? "Mở report" : "Tìm"), h2("Esc", "Thôi gõ")]];
      else if (panel && !panel.open) keys = [[h2("↑↓", "Chọn mục"), h2("Enter", "Mở"), h2("Esc", "Đóng (đã áp dụng)")]];
      else if (panel) {
        const multi = fields()[panel.field]?.multi;
        keys = [[h2("↑↓", "Chọn"), h2(multi ? "Space/Enter" : "Enter", multi ? "Bật/tắt" : "Áp dụng"), h2("gõ chữ", "Lọc danh sách"), h2("Esc", "Quay lại")]];
      } else {
        const cur = entries[sel];
        const enter: Hint =
          tab === "mine" && cur?.hdr ? h2("Enter", cur.open ? "Thu gọn nhóm" : "Mở nhóm")
          : tab === "mine" && cur?.more ? h2("Enter", "Hiện hết nhóm")
          : !split && view === "list" ? h2("Enter", "Xem chi tiết")
          : h2("Enter", "Lấy việc (Board · /cook · chép)");
        const clr = fltCount() || sort !== "updated" ? [h2("x", "Xoá lọc")] : [];
        const filt = tab === "mine" ? [h2("f", "Lọc"), ...clr, h2("r", "Vai trò"), h2("1-6", "Nhóm")] : tab === "report" ? [] : [h2("f", "Lọc & sắp xếp"), ...clr, h2("m", "Của tôi"), h2("s", "Trạng thái")];
        const nav =
          !split && view === "detail"
            ? [h2("↑↓", "Đổi mục"), h2("PgUp/PgDn", "Cuộn"), h2("Esc", "Về danh sách")]
            : [h2("↑↓", "Chọn"), h2("/", "Tìm"), ...filt, h2("Tab", "Đổi loại"), h2("Space", "Chọn nhiều"), ...(split ? [h2("PgUp/PgDn", "Cuộn chi tiết")] : []), h2("Esc", "Thoát")];
        keys = [[enter, h2("g", "Giao cho Board"), h2("c", "Làm với /cook"), h2("o", "Mở PMS")], nav];
      }
      // Wrap between hints, never inside one ("Esc" and "Thoát" stay together). Line numbers are
      // fixed once the body height is known, so collect first.
      const footRows: [string, () => void][][] = [];
      for (const group of keys) {
        let cur: [string, () => void][] = [];
        let w = 0;
        group.forEach(([k, l], i) => {
          const text = i === 0 && group === keys[0] ? theme.bold(hint(k, l)) : hint(k, l);
          const data = KEY_DATA[k] ?? (k.length === 1 ? k : "");
          const tw = visibleWidth(text);
          if (cur.length && w + 3 + tw > inner - 2) {
            footRows.push(cur);
            cur = [];
            w = 0;
          }
          w += (cur.length ? 3 : 0) + tw;
          cur.push([text, data ? () => handleInput(data) : (undefined as any)]);
        });
        if (cur.length) footRows.push(cur);
      }
      const note = busy || (error && entries.length ? c("error", error) : "") || (marked.size ? c("success", `Đã chọn ${marked.size} mục: g để giao hết cho Board`) : "");
      // Body fills the terminal: header + separator + body + separator + note + hints + bottom border.
      const h = Math.max(4, termRows - head.length - 2 - (note ? 1 : 0) - footRows.length - 1);
      bodyH = h;
      const lines = [...head];
      const bodyY = head.length + 1;
      if (split) {
        const L = Math.floor(inner * 0.45);
        const R = inner - L - 1;
        lines.push(b(`├${"─".repeat(L)}┬${"─".repeat(R)}┤`));
        const lv = leftLines(L, h, width >= WIDE && !mine && tab !== "report");
        const right = panel ? panelLines(R, h) : rightLines(R);
        if (!panel) pvTop = Math.max(0, Math.min(pvTop, Math.max(0, right.length - h)));
        const rv = panel ? right : right.slice(pvTop, pvTop + h);
        const hv = hoverIdx - top;
        for (let i = 0; i < h; i++) {
          const l = i === hv && hoverIdx !== sel && lv[i] ? `\x1b[48;5;236m${pad(lv[i], L)}\x1b[49m` : pad(lv[i] ?? "", L);
          lines.push(`${b("│")}${l}${b("│")}${pad(rv[i] ?? "", R)}${b("│")}`);
        }
        lines.push(b(`├${"─".repeat(L)}┴${"─".repeat(R)}┤`));
        listBox = { y: bodyY, h, x0: 1, x1: 1 + L };
        detailBox = { y: bodyY, h, x0: 2 + L, x1: 2 + L + R };
      } else {
        lines.push(b(`├${"─".repeat(inner)}┤`));
        let body: string[];
        if (panel) body = panelLines(inner, h);
        else if (view === "detail") {
          const right = rightLines(inner);
          pvTop = Math.max(0, Math.min(pvTop, Math.max(0, right.length - h)));
          body = right.slice(pvTop, pvTop + h);
        } else body = leftLines(inner, h, false);
        for (let i = 0; i < h; i++) lines.push(row(body[i] ?? ""));
        lines.push(b(`├${"─".repeat(inner)}┤`));
        const box = { y: bodyY, h, x0: 1, x1: 1 + inner };
        listBox = view === "list" && !panel ? box : { y: 0, h: 0, x0: 0, x1: 0 };
        detailBox = view === "detail" && !panel ? box : { y: 0, h: 0, x0: 0, x1: 0 };
      }
      if (note) lines.push(row(` ${note}`));
      for (const r of footRows) lines.push(row(clickBar(lines.length, r, S)));
      lines.push(b(`╰${"─".repeat(inner)}╯`));
      return lines;
    }

    function mouse(m: { col: number; row: number; wheel: number | null; leftClick: boolean; motion: boolean }) {
      const inBox = (bx: typeof listBox) => m.row >= bx.y && m.row < bx.y + bx.h && m.col >= bx.x0 && m.col < bx.x1;
      if (m.wheel) {
        if (inBox(detailBox)) pvTop = Math.max(0, pvTop + m.wheel * 3);
        else if (inBox(listBox)) return move(m.wheel * 3);
        return redraw();
      }
      const idx = inBox(listBox) ? top + (m.row - listBox.y) : -1;
      const over = idx >= 0 && idx < entries.length ? idx : -1;
      if (m.motion) {
        if (over !== hoverIdx) {
          hoverIdx = over;
          redraw();
        }
        return;
      }
      if (!m.leftClick || busy) return;
      if (typing || panel) {
        // A click outside the field or panel just closes it.
        typing = false;
        panel = null;
        return redraw();
      }
      const hit = hits.find(([y, x0, x1]) => y === m.row && m.col >= x0 && m.col < x1);
      if (hit) return hit[3]();
      if (over < 0) return;
      const e = entries[over];
      const double = lastClick.idx === over && Date.now() - lastClick.at < 400;
      lastClick = { idx: over, at: Date.now() };
      sel = over;
      if (!isRow(e)) return openRow(e);
      if (double) return handleInput("\r");
      preview();
      redraw();
    }

    function handleInput(data: string) {
      // Mouse reports (fullscreen overlay); an omp without parseSgrMouse never sends them.
      const m = data.startsWith("\x1b[<") ? parseSgrMouse?.(data) : null;
      if (m) return mouse(m);
      if (busy) return;
      if (panel) return panelInput(data);
      if (typing) {
        if (matchesKey(data, "escape")) typing = false;
        else if (matchesKey(data, "enter")) {
          typing = false;
          // The inbox is already here: search it in place.
          if (tab === "mine") {
            buildInbox();
            top = 0;
            preview();
          } else void load(true);
        } else input.handleInput(data);
        redraw();
        return;
      }
      const split = lastWidth >= NARROW;
      if (!split && view === "detail" && (matchesKey(data, "escape") || matchesKey(data, "left"))) {
        view = "list";
        return redraw();
      }
      if (matchesKey(data, "escape") && tab === "mine" && (only || input.getValue())) {
        // Esc first drops the group filter and the search, then closes.
        only = null;
        input.setValue("");
        buildInbox();
        preview();
        return redraw();
      }
      if (matchesKey(data, "escape")) {
        clearTimeout(pvTimer);
        return done(null);
      }
      if (matchesKey(data, "up")) return move(-1);
      if (matchesKey(data, "down")) return move(1);
      if (matchesKey(data, "pageDown")) {
        pvTop += rows() - 2;
        return redraw();
      }
      if (matchesKey(data, "pageUp")) {
        pvTop = Math.max(0, pvTop - rows() + 2);
        return redraw();
      }
      const order: Tab[] = canReport ? ["mine", "ticket", "task", "report"] : ["mine", "ticket", "task"];
      if (matchesKey(data, "shift+tab")) return setTab(order[(order.indexOf(tab) + order.length - 1) % order.length]);
      if (matchesKey(data, "tab")) return setTab(order[(order.indexOf(tab) + 1) % order.length]);
      if (matchesKey(data, "enter")) {
        if (entries[sel] && !isRow(entries[sel])) return openRow(entries[sel]);
        if (!split && view === "list") {
          if (!entries[sel]) return;
          view = "detail";
          pvTop = 0;
          return redraw();
        }
        return void finish("menu");
      }
      if (matchesKey(data, "space")) {
        const e = entries[sel];
        if (isRow(e)) {
          if (marked.has(keyOf(e))) marked.delete(keyOf(e));
          else marked.set(keyOf(e), e);
        }
        return move(1);
      }
      if (tab === "mine") {
        if (data === "r") {
          const rs: Role[] = ["all", "processing", "verification", "reception"];
          return setRole(rs[(rs.indexOf(role) + 1) % rs.length]);
        }
        const n = Number(data);
        if (/^[1-6]$/.test(data)) {
          const g = groupCounts()[n - 1]?.g;
          if (g) return setOnly(g.key);
          return;
        }
      }
      switch (data) {
        case "/":
          view = "list";
          typing = true;
          return redraw();
        case "f":
          return openPanel();
        case "x":
          if (tab === "report" || !(fltCount() || sort !== "updated")) return;
          return clearFilter();
        case "m":
          if (tab === "report" || tab === "mine") return;
          mine = !mine;
          flt.owner = "";
          remember();
          return void load(true);
        case "s":
          if (tab === "report" || tab === "mine") return;
          status = status === "open" ? "done" : status === "done" ? "all" : "open";
          // The preset replaces any exact statuses picked in the panel.
          flt.statuses = [];
          remember();
          return void load(true);
        case "g":
          return void finish("board");
        case "c":
          return void finish("cook");
        case "o": {
          const url = entries[sel]?.url || report?.url;
          if (url) void pi.exec(process.platform === "darwin" ? "open" : "xdg-open", [url]).catch(() => undefined);
          return;
        }
      }
    }

    void load(true);
    return { render, handleInput, invalidate: () => input.invalidate() };
  }

  async function createOnBoard(ctx: ExtensionContext, picks: Pick[]) {
    if (!here) return ctx.ui.notify("Thư mục này chưa là dự án trên Board. Mở omp trong thư mục dự án, hoặc tạo trên web.", "warning");
    const wf = await call("GET", "/api/board/workflows").catch(() => ({ commands: [] }));
    const cook = (wf.commands ?? []).some((c: any) => c.name === "cook" && c.enabled);
    const ids: string[] = [];
    for (const p of picks) ids.push((await call("POST", "/api/board", { title: p.title, request: p.request, workflow: cook ? "cook" : undefined, source: p.source })).id);
    ctx.ui.notify(`✓ Đã tạo ${ids.join(", ")} · ${cook ? "/cook" : "/feature"} · bấm Bắt đầu trong /board hoặc trên web`, "info");
    void refresh(ctx, gen);
  }

  async function pmsMenu(ctx: ExtensionContext) {
    await refresh(ctx, gen);
    if (!up) {
      ctx.ui.notify(`Board chưa chạy ở ${base}: /pms dùng tài khoản PMS đã kết nối trên Board.`, "warning");
      return;
    }
    const st = await client(base, () => "")("GET", "/api/board/pms/status");
    if (!st.configured) {
      ctx.ui.notify("Chưa kết nối PMS. Trên web: Board → nút PMS → Kết nối.", "warning");
      return;
    }
    // Loaded here, not at the top: if an omp release moves these exports, only the
    // two-pane view breaks, never the footer, /board or the coordinator's tools.
    let T: Tui;
    try {
      T = await import("@oh-my-pi/pi-tui");
    } catch {
      ctx.ui.notify("Bản omp này chưa mở được giao diện /pms. Dùng nút Tạo task trên web.", "warning");
      return;
    }
    // "Mới đổi" counts from the previous /pms; the stamp moves when this one closes.
    const seenFile = join(homedir(), ".cache", "ckit", "pms-last-look");
    let since = "";
    try {
      since = readFileSync(seenFile, "utf8").trim();
    } catch {
      /* first look */
    }
    const opened = new Date();
    const res = await ctx.ui.custom<Picked>((tui, theme, _kb, done) => pmsBrowser(T, tui, theme, done, !!st.report, since), {
      // Fullscreen (alternate screen, mouse on), top-left so a mouse row is a rendered line.
      overlay: true,
      overlayOptions: { anchor: "top-left", width: "100%", maxHeight: "100%", margin: 0, fullscreen: true },
    });
    try {
      mkdirSync(dirname(seenFile), { recursive: true });
      const p2 = (n: number) => String(n).padStart(2, "0");
      const o = opened;
      writeFileSync(seenFile, `${o.getFullYear()}-${p2(o.getMonth() + 1)}-${p2(o.getDate())} ${p2(o.getHours())}:${p2(o.getMinutes())}:${p2(o.getSeconds())}\n`);
    } catch {
      /* next look counts from the older stamp */
    }
    if (!res?.picks.length) return;
    const p = res.picks[0];
    let action: string = res.action;
    if (action === "menu") {
      const how = await ctx.ui.select(p.title, ["Giao cho Board (chạy nền, duyệt sau)", "Làm ở đây với /cook (điền sẵn, bạn nhấn Enter)", "Chép vào ô nhập"]);
      if (!how) return;
      action = how.startsWith("Giao") ? "board" : how.startsWith("Làm") ? "cook" : "copy";
    }
    if (action === "board") await createOnBoard(ctx, res.picks);
    else if (action === "cook") ctx.ui.setEditorText(`/cook ${p.title}\n\n${p.request}`);
    else ctx.ui.setEditorText(`${p.title}\n\n${p.request}`);
  }

  pi.registerCommand("board", {
    description: "Board: việc đang chờ bạn, duyệt / trả lời / chạy lại ngay trong omp",
    handler: async (_a, ctx) => boardMenu(ctx).catch((e: Error) => ctx.ui.notify(`Board: ${e.message}`, "error")),
  });
  pi.registerCommand("pms", {
    description: "Lấy ticket / task / report từ PMS: giao cho Board hoặc làm ngay ở đây",
    handler: async (_a, ctx) => pmsMenu(ctx).catch((e: Error) => ctx.ui.notify(`PMS: ${e.message}`, "error")),
  });
}
