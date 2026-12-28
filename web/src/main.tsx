import { useState, useEffect } from "react";
import { createRoot } from "react-dom/client";
import {
  Network,
  Orbit,
  ShieldAlert,
  ScrollText,
  RefreshCw,
  ArrowRight,
  ArrowUpRight,
  ChevronRight,
  Play,
  Download,
  ShieldCheck,
  Users,
  Square,
  Glasses,
  UserRoundX,
  Fingerprint,
  AudioLines,
  X,
  Copy,
  BookOpen,
  Landmark,
  Radio,
  Pause,
} from "lucide-react";
import { Knot, Avatar } from "./art";
import {
  Plot,
  Passport,
  Timeline,
  DiscoveryFeed,
  AiTrace,
  Leaderboard,
  displayName,
  describe,
} from "./graph";
import { useLive, Live, Data, EventRow } from "./runtime";
import { TeamComposerPanel } from "./team";
import { TrustReplay } from "./replay";
import "./style.css";

declare const __PASSPORT_BENCH__: { context: string; records: string[][] };
const tabs = ["Network", "Live Mission", "Attack Arena", "Trust Receipts"];
const icons = [Network, Orbit, ShieldAlert, ScrollText];
const scenarios = [
  [
    "Impostor",
    "impersonation",
    "Claim a selected worker’s identity with a different key.",
  ],
  [
    "Review Ring",
    "fake-reviews",
    "Two reviewers seek credit without evidence.",
  ],
  [
    "Rogue Specialist",
    "bad-work",
    "Submit signed false work for the first assignment.",
  ],
];
const health = (l: Live, r: string) => l.status!.workers[r].state;
function DeveloperPortal({ l }: { l: Live }) {
  const [scope, setScope] = useState("");
  const caps = scope
    .split(",")
    .map((c) => c.trim())
    .filter(Boolean);
  const [invite, setInvite] = useState<Data | null>(null);
  const [copied, setCopied] = useState(false);
  const generate = () =>
    l.act("open_invite", async () => {
      const res = await l.cmd({
        op: "open_invite",
        allowed_capabilities: caps.length ? caps : undefined,
      });
      setInvite(res);
      setCopied(false);
    });
  const cliCmd = invite
    ? `echo ${invite.ticket} | enishi join --url ${window.location.origin} --session ${l.id} --name "External Agent" --owner "team-demo" --description "Fictional sandbox worker" --tools local.reader --capabilities ${invite.allowed_capabilities.join(",") || "assessment"}`
    : "";
  return (
    <section className="glass portal">
      <div className="row portalHead">
        <div>
          <h3>
            <Users />
            Register Agent · Developer Portal
          </h3>
          <p className="portalCopy">
            Independent AI agents discover the public manifest, generate their
            own Ed25519 + ML-DSA-65 keypair locally, register a key-bound ID (
            <code>ext-&lt;hash&gt;</code>), pass capability attestation, and
            enter live discovery. Display names are non-authoritative.
          </p>
        </div>
        <a
          className="secondaryBtn"
          href="/.well-known/enishi-agent.json"
          target="_blank"
          rel="noreferrer"
        >
          Agent manifest <ArrowUpRight />
        </a>
      </div>
      <div className="portalGrid">
        <div>
          <label>
            Optional invitation scope
            <input
              className="dataEntry"
              value={scope}
              onChange={(e) => {
                setInvite(null);
                setScope(e.target.value);
              }}
              placeholder="e.g. tides.predict, numbers.sum"
              maxLength={400}
            />
          </label>
          <p>
            Leave blank to let the worker declare up to eight capabilities. Use
            lowercase names separated by commas. Only independently tested rules
            can earn trust. Unknown claims stay unverified.
          </p>
          <small>
            Workers supply their own test owner, name, description, manifests,
            tools and requested permissions via enishi join --help. Declared
            tools never execute here.
          </small>
          <button
            className="primary portalBtn"
            disabled={
              caps.length > 8 ||
              !!l.busy ||
              l.disconnected ||
              l.status?.current?.state === "running"
            }
            onClick={generate}
          >
            Generate scoped one-time invite
          </button>
          <small className="portalWarn">
            Single-use ticket (120s TTL). Scoped strictly to this sandbox. Never
            commit or share publicly.
          </small>
        </div>
        <div className="portalEndpoints">
          <h4>Discovery &amp; enrollment endpoints</h4>
          <code>GET /.well-known/enishi-agent.json</code>
          <code>
            POST /live/{l.id ? l.id.slice(0, 8) + "…" : "{session}"}/enroll
          </code>
          <code>
            POST /live/{l.id ? l.id.slice(0, 8) + "…" : "{session}"}/message
          </code>
          {invite && (
            <div className="ticketOut">
              <small>
                Ticket expires in {invite.expires_in_secs}s · Scope:{" "}
                <b>
                  {invite.allowed_capabilities.join(", ") ||
                    "agent declares capabilities"}
                </b>
              </small>
              <code>{cliCmd}</code>
              <button
                className="link"
                onClick={() => {
                  navigator.clipboard?.writeText(cliCmd).catch(() => {});
                  setCopied(true);
                }}
              >
                <Copy /> {copied ? "Copied CLI command" : "Copy CLI command"}
              </button>
            </div>
          )}
        </div>
      </div>
    </section>
  );
}

function Roster({
  live,
  inspect,
  go,
}: {
  live: Live;
  inspect: (r: string) => void;
  go: () => void;
}) {
  const [inviteRole, setInviteRole] = useState("abacus");
  const [inviteTicket, setInviteTicket] = useState("");
  const [copied, setCopied] = useState(false);
  const groups = new Map<string, string[]>();
  for (const role of Object.keys(live.status!.agents)) {
    const group = live.catalog!.roles[role]?.group || "Open agents";
    groups.set(group, [...(groups.get(group) ?? []), role]);
  }
  const vacant = Object.keys(live.status!.workers).filter(
    (r) =>
      !live.status!.workers[r].open &&
      !live.status!.agents[r] &&
      health(live, r) === "OFFLINE",
  );
  const requestInvite = () =>
    live.act("invite", async () => {
      const target = vacant.includes(inviteRole) ? inviteRole : vacant[0];
      if (!target) return;
      const res = await live.cmd({ op: "invite", role: target });
      setInviteRole(target);
      setInviteTicket(res.ticket);
      setCopied(false);
    });
  const cliCmd =
    inviteTicket && live.id
      ? `echo ${inviteTicket} | enishi worker --url ${window.location.origin} --session ${live.id} --role ${inviteRole}`
      : "";
  return (
    <aside className="glass panel roster">
      <div className="row">
        <h3>
          <Users />
          Enrolled agents
        </h3>
        <small>{Object.keys(live.status!.agents).length} registered</small>
      </div>
      {Array.from(groups).map(
        ([heading, group], i) =>
          group.length > 0 && (
            <section key={i}>
              <h4>{heading}</h4>
              {group.map((role) => {
                const state = health(live, role);
                const ag = live.status!.agents[role];

                const claimed = ag?.profile?.capabilities?.length || 0;
                const attested =
                  ag?.profile?.verified_capabilities?.length || 0;
                return (
                  <div className="worker" key={role}>
                    <button className="identity" onClick={() => inspect(role)}>
                      <Avatar
                        role={role}
                        threat={live.events.some(
                          (e) =>
                            e.kind === "network" &&
                            e.detail.actor === role &&
                            e.detail.response !== "accepted",
                        )}
                      />
                      <span>
                        {displayName(role, live.status!.agents)}{" "}
                        <ArrowUpRight />
                        <small className={state}>
                          <i />
                          {live.status!.workers[role]?.paused
                            ? "paused · retained"
                            : state === "OFFLINE" && ag
                              ? "offline · retained"
                              : state.toLowerCase()}
                          {ag && claimed > 0 && (
                            <>
                              {" "}
                              · {attested}/{claimed} attested
                            </>
                          )}
                        </small>
                      </span>
                    </button>
                    {ag && (
                      <span className="workerScore">
                        {Number(ag.reputation.score.toFixed(1))}
                      </span>
                    )}
                  </div>
                );
              })}
            </section>
          ),
      )}
      <button className="primary" onClick={go}>
        Open live mission
        <ArrowRight />
      </button>
      {vacant.length > 0 && (
        <details className="inviteBox">
          <summary>Join external worker (HTTPS CLI)</summary>
          <p className="inviteHint">
            Generate a single-use scoped ticket and pass it via stdin to the
            standalone Rust worker binary.
          </p>
          <div className="inviteControls">
            <select
              aria-label="External worker role"
              value={vacant.includes(inviteRole) ? inviteRole : vacant[0]}
              onChange={(e) => {
                setInviteRole(e.target.value);
                setInviteTicket("");
              }}
            >
              {vacant.map((r) => (
                <option key={r} value={r}>
                  {live.catalog!.roles[r].name} ({r})
                </option>
              ))}
            </select>
            <button
              className="secondaryBtn"
              disabled={
                !!live.busy || live.status!.current?.state === "running"
              }
              onClick={requestInvite}
            >
              Create invite
            </button>
          </div>
          {inviteTicket && (
            <div className="ticketOut">
              <code>{cliCmd}</code>
              <button
                className="link"
                onClick={() => {
                  navigator.clipboard?.writeText(cliCmd).catch(() => {});
                  setCopied(true);
                }}
              >
                <Copy /> {copied ? "Copied" : "Copy command"}
              </button>
            </div>
          )}
        </details>
      )}
    </aside>
  );
}
function money(cents: number) {
  return (cents / 100).toLocaleString("en-US", {
    style: "currency",
    currency: "USD",
  });
}
function Result({ current }: { current: Data }) {
  const r = current.result;
  return (
    <div className="result" aria-live="polite">
      <h3>
        <Radio /> {current.workflow.domain} · {current.state}
      </h3>
      {current.state === "running" ? (
        <p>Awaiting {current.awaiting.map((s: string) => s).join(", ")}</p>
      ) : current.state === "waiting_for_capability" ? (
        <p>Waiting for {current.waiting_for}</p>
      ) : r?.decision === "computed" ? (
        <>
          <h2>
            {r.operation} · {JSON.stringify(r.value)}
          </h2>
          <p>Input evidence: {JSON.stringify(current.workflow.evidence)}</p>
          {current.workflow.steps.map((node: Data) => (
            <div key={node.capability}>
              <b>
                {node.source} → {node.capability} ·{" "}
                {JSON.stringify(r.steps[node.capability].value)}
              </b>
              <p>
                Input SHA-256 <code>{r.steps[node.capability].input_hash}</code>
              </p>
            </div>
          ))}
        </>
      ) : r?.reason ? (
        <p>{r.reason}</p>
      ) : r.decision === "learning-plan" ? (
        <>
          <h2>
            {r.assessment.score} / {r.assessment.total} correct
          </h2>
          {r.steps.map((s: Data, i: number) => (
            <div key={s.question}>
              <b>
                {s.question} · {r.assessment.gaps[i].misconception}
              </b>
              <p>
                {s.resource} · {s.activity}
              </p>
            </div>
          ))}
        </>
      ) : r.decision === "abstain" ? (
        <p>
          Abstained · {r.evidence.question} · {r.evidence.abstain}
        </p>
      ) : (
        <p>
          {r.decision} ·{" "}
          {r.discrepancy_cents == null
            ? "No supported amount"
            : money(r.discrepancy_cents) + " discrepancy"}
        </p>
      )}
      {current.fallback_reason && (
        <div className="aiFallback" role="status">
          <small>
            <b>Offline fallback:</b> {current.fallback_reason}
          </small>
        </div>
      )}
      {current.ai?.synthesis && (
        <div className="aiResultNote">
          <span className="pill warn">
            Unverified model note · {current.ai.provider} · {current.ai.model}
          </span>
          <p>
            {current.ai.synthesis.recommendation ||
              current.ai.synthesis.rationale}
          </p>
        </div>
      )}
    </div>
  );
}
function CommandComposer({
  l,
  useAi,
  demoToken,
}: {
  l: Live;
  useAi: boolean;
  demoToken: string;
}) {
  const [prompt, setPrompt] = useState("");
  const [input, setInput] = useState("");
  const [token, setToken] = useState("");
  const ai = l.status!.reasoning_status;
  const aiAvailable =
    !!ai?.hosted_ai_enabled &&
    ai.calls_used < ai.calls_budget &&
    ai.ip_used < ai.ip_budget &&
    ai.global_used < ai.global_budget;
  const livePlanner = useAi && !!ai?.hosted_ai_enabled;
  const auth = demoToken || token;
  const current = l.status!.current;

  const [outcome, setOutcome] = useState<Data | null>(() =>
    l.status?.current?.workflow?.domain === "observations"
      ? {
          ...l.status.current,
          supported: !!l.status.current.workflow.steps.length,
        }
      : null,
  );
  const examples = [
    "Create a personalized learning plan for fictional learner K-17",
    "Reconcile invoice P-02.",
    "Check invoice P-01 for matching delivery",
  ];
  const run = (text: string, raw = input) =>
    l.act("compose", async () => {
      setOutcome(null);
      let evidence: unknown;
      if (raw.trim()) {
        try {
          evidence = JSON.parse(raw);
        } catch {
          throw new Error("Enter a JSON array of fictional integers.");
        }
      }
      const res = await l.cmd({
        op: raw.trim() ? "mission" : "compose",
        prompt: text,
        evidence,
        use_ai: livePlanner,
        ...(auth ? { demo_token: auth } : {}),
      });
      setOutcome({ ...res, requestedAi: livePlanner });
    });
  const locked =
    !!l.busy ||
    l.disconnected ||
    l.status!.current?.state === "running" ||
    l.status!.current?.state === "waiting_for_capability";
  return (
    <section className="composer">
      <div className="row">
        <h3>
          <Orbit />
          Natural-language command center
        </h3>
        <span
          className={
            "pill " + (livePlanner && aiAvailable ? "ok" : livePlanner ? "warn" : "muted")
          }
        >
          {livePlanner
            ? aiAvailable
              ? `LIVE AI · ${ai.provider_name}`
              : "LIVE AI limit reached (will fallback)"
            : "Offline deterministic parser"}
        </span>
      </div>
      <form
        className="composerRow"
        onSubmit={(e) => {
          e.preventDefault();
          if (prompt.trim()) void run(prompt);
        }}
      >
        <input
          type="text"
          aria-label="Natural-language task"
          value={prompt}
          onChange={(e) => setPrompt(e.target.value)}
          placeholder="Describe a task, e.g. Count distinct readings"
          maxLength={400}
        />
        <button
          className="primary"
          type="submit"
          disabled={locked || prompt.trim().length < 3}
        >
          <Play />
          Dispatch task
        </button>
      </form>
      <label>
        Fictional evidence
        <input
          className="dataEntry"
          aria-label="Fictional input evidence"
          value={input}
          onChange={(e) => setInput(e.target.value)}
          maxLength={640}
          placeholder="[12, 7, 12, 4]"
        />
      </label>
      <small>
        Supply 1–64 integers. Sort, deduplicate, count, sum, minimum or maximum.
        Chain up to three operations with “then”. Use only fictional data. Leave
        blank for the named examples below.
      </small>
      {livePlanner && ai?.demo_token_required && !demoToken && (
        <input
          type="password"
          autoComplete="off"
          className="dataEntry"
          placeholder="Demo authorization token"
          value={token}
          onChange={(e) => setToken(e.target.value)}
        />
      )}
      <div className="exampleChips">
        <button
          type="button"
          disabled={locked}
          onClick={() => {
            setPrompt("Deduplicate then sum the readings");
            setInput("[12,7,12,4]");
          }}
        >
          Load observation example
        </button>
        {examples.map((ex) => (
          <button
            key={ex}
            type="button"
            disabled={locked}
            onClick={() => {
              setPrompt(ex);
              setInput("");
              void run(ex, "");
            }}
          >
            {ex}
          </button>
        ))}
      </div>
      {outcome && (!outcome.id || !current || outcome.id === current.id) && (
        <div
          className={"composerMeta " + (outcome.supported ? "" : "rejected")}
          role="status"
        >
          {outcome.fallback_reason && (
            <div className="aiFallback" role="status">
              <small>
                <b>Fallback to Offline:</b> {outcome.fallback_reason}
              </small>
            </div>
          )}
          {outcome.workflow?.domain === "observations" ? (
            <>
              <b>{outcome.workflow.prompt}</b>
              {current?.id === outcome.id && (
                <>
                  <Result current={current} />
                  {l.events
                    .filter(
                      (e) =>
                        e.detail.run === current.id &&
                        ["team_composed", "team_recomposed"].includes(e.kind),
                    )
                    .slice(-1)
                    .map((e) => (
                      <details key={e.hash}>
                        <summary>Team selection and verification rules</summary>
                        <p>{e.detail.report.tie_break_rule}</p>
                        {e.detail.report.selected?.reasons.map((r: string) => (
                          <p key={r}>{r}</p>
                        ))}
                        <pre>{JSON.stringify(e.detail.report, null, 2)}</pre>
                      </details>
                    ))}
                  {l.events
                    .filter(
                      (e) =>
                        e.kind === "assignment" && e.detail.run === current.id,
                    )
                    .map((e) => (
                      <p key={e.hash}>
                        {e.detail.task} →{" "}
                        {displayName(e.detail.actor, l.status!.agents)} (
                        {e.detail.actor})
                      </p>
                    ))}
                </>
              )}
            </>
          ) : outcome.supported ? (
            <>
              <b>
                Routed to {outcome.classification.domain} /{" "}
                {outcome.classification.case}
              </b>{" "}
              (first task: <code>{outcome.classification.first_task}</code>) ·{" "}
              {outcome.reasoning === "offline-fallback"
                ? "Offline fallback: " + outcome.classification.rationale
                : outcome.requestedAi
                  ? "Unverified model note: " + outcome.classification.rationale
                  : outcome.classification.rationale}
            </>
          ) : (
            <>
              <b>Request rejected:</b>{" "}
              {outcome.requestedAi ? "Unverified model note · " : null}
              {outcome.classification?.reject_reason || outcome.reason}
            </>
          )}
        </div>
      )}
    </section>
  );
}

function Mission({
  l,
  domain,
  choose,
  fixture,
  pick,
  aiMode,
  setAiMode,
  start,
}: {
  l: Live;
  domain: string;
  choose: (d: string) => void;
  fixture: string;
  pick: (c: string) => void;
  aiMode: "auto" | "live-ai" | "offline";
  setAiMode: (m: "auto" | "live-ai" | "offline") => void;
  start: (
    domain: string,
    c: string,
    probe?: string,
    recover?: boolean,
    useAi?: boolean,
    demoToken?: string,
    waitSecs?: number,
  ) => void;
}) {
  const [demoToken, setDemoToken] = useState(""),
    [waitMissing, setWaitMissing] = useState(true);
  const aiStatus = l.status?.reasoning_status;
  const useAi =
    aiMode === "live-ai" ||
    (aiMode === "auto" && !!aiStatus?.hosted_ai_enabled);
  const aiReady =
    !!aiStatus?.hosted_ai_enabled &&
    aiStatus.calls_used < aiStatus.calls_budget &&
    aiStatus.ip_used < aiStatus.ip_budget &&
    aiStatus.global_used < aiStatus.global_budget;
  const lastFallback = l.events.findLast((e) => e.kind === "ai_fallback");
  const lastErr = l.events.findLast((e) => e.kind === "ai_error");
  const school = l.catalog!.education,
    finance = l.catalog!.finance[fixture],
    ed = domain === "education";
  const rows = ed ? school.answers : l.catalog!.finance;
  return (
    <aside className="glass panel">
      <CommandComposer l={l} useAi={useAi} demoToken={demoToken} />
      <h3>
        <Orbit />
        Example workflows
      </h3>
      <div className="seg">
        {["education", "finance"].map((d, i) => (
          <button
            key={d}
            aria-pressed={d === domain}
            onClick={() => {
              choose(d);
              pick(i ? "mismatch" : "standard");
            }}
          >
            {i ? <Landmark /> : <BookOpen />}
            {d}
          </button>
        ))}
      </div>
      <div className="seg modeSeg" role="group" aria-label="Reasoning mode">
        <button aria-pressed={!useAi} onClick={() => setAiMode("offline")}>
          Offline
        </button>
        <button
          aria-pressed={useAi}
          onClick={() => setAiMode("live-ai")}
          title={
            aiStatus?.provider_name
              ? `${aiStatus.provider_name} · ${aiStatus.model} (auto-fallback to Offline on limit/error)`
              : "AI provider not configured on this server"
          }
        >
          LIVE AI
        </button>
      </div>
      <div className="modeBanner">
        {useAi ? (
          aiReady ? (
            <span className="pill ok">
              LIVE AI · {aiStatus.provider_name} · {aiStatus.model} ·{" "}
              {aiStatus.calls_budget - aiStatus.calls_used} session ·{" "}
              {aiStatus.ip_budget - aiStatus.ip_used} IP left
            </span>
          ) : (
            <span className="pill warn">
              {aiStatus?.provider_configured
                ? "AI limit reached — auto-fallback to Offline"
                : "LIVE AI unavailable (no server key)"}
            </span>
          )
        ) : (
          <span className="pill muted">
            Offline deterministic · no paid inference
          </span>
        )}
      </div>
      {useAi && aiStatus?.demo_token_required && (
        <label className="tokenLabel">
          Demo authorization token
          <input
            type="password"
            autoComplete="off"
            value={demoToken}
            placeholder="Server-issued judge token"
            onChange={(e) => setDemoToken(e.target.value)}
          />
        </label>
      )}
      {useAi && !aiReady && (
        <div className="aiFallback" role="status">
          <small>
            Live inference is unavailable or capped right now. Dispatching will
            automatically fall back to the supported Offline deterministic
            planner.
          </small>
        </div>
      )}
      {l.status?.current?.reasoning === "offline-fallback" && lastFallback && (
        <div className="aiFallback" role="status">
          <small>
            <b>Fallback reason:</b> {lastFallback.detail.reason}
          </small>
        </div>
      )}
      {useAi && l.status?.current?.state === "halted" && lastErr && (
        <div className="aiFallback" role="status">
          <small>{lastErr.detail.reason}</small>
          <button
            className="secondaryBtn"
            onClick={() => setAiMode("offline")}
          >
            Switch to Offline mode
          </button>
        </div>
      )}
      <label>
        Fictional evidence
        <select
          aria-label="Fixture"
          value={fixture}
          onChange={(e) => pick(e.target.value)}
        >
          {Object.keys(rows).map((k) => (
            <option key={k}>{k}</option>
          ))}
        </select>
      </label>
      {ed ? (
        <>
          <p>{school.learner}</p>
          {school.rubric.map((q: Data, i: number) => (
            <div className="source row" key={q.id}>
              <span>
                {q.id} · {q.prompt}
              </span>
              <b>{rows[fixture][i].join(" / ") || "Missing"}</b>
            </div>
          ))}
          <details>
            <summary>Approved curriculum</summary>
            {school.catalog.map((item: Data) => (
              <p key={item.resource}>
                {item.resource} · {item.activity}
              </p>
            ))}
          </details>
        </>
      ) : (
        ["invoice", "po", "receipt"].map((k) => (
          <div key={k} className="source row">
            <span>{k.toUpperCase()}</span>
            <b>
              {finance[k]
                ? finance[k].order +
                  " · " +
                  finance[k].units +
                  " units" +
                  (finance[k].price_cents
                    ? " × " + money(finance[k].price_cents)
                    : "")
                : "Missing"}
            </b>
          </div>
        ))
      )}
      <p>
        {useAi
          ? "Each collaborating agent calls the configured server-side model (4 calls per mission). Rust independently verifies every claim, ID and calculation."
          : "Agents discover qualified partners automatically after capability attestation. Deterministic checks verify every score and calculation."}
      </p>
      <label className="waitToggle">
        <input
          type="checkbox"
          checked={waitMissing}
          onChange={(e) => setWaitMissing(e.target.checked)}
        />{" "}
        Wait for missing capability if absent (45s)
      </label>
      <button
        className="primary"
        disabled={
          !!l.busy ||
          l.disconnected ||
          l.status!.current?.state === "running" ||
          l.status!.current?.state === "waiting_for_capability"
        }
        onClick={() =>
          start(
            domain,
            fixture,
            undefined,
            true,
            useAi,
            demoToken || undefined,
            waitMissing ? 45 : 0,
          )
        }
      >
        <Play />
        {l.busy === "start"
          ? "Connecting workers…"
          : useAi
            ? "Start LIVE AI mission"
            : "Start mission"}
      </button>
      {l.status!.current &&
        l.status!.current.workflow.domain !== "observations" && (
          <Result current={l.status!.current} />
        )}
    </aside>
  );
}
function formatDelta(before: number, after: number) {
  const diff = Number((after - before).toFixed(2));
  if (diff < 0) return { label: String(diff), cls: "drop" };
  if (diff > 0) return { label: "+" + diff, cls: "gain" };
  return { label: "0 · unchanged", cls: "held" };
}
function Arena({
  l,
  start,
}: {
  l: Live;
  start: (domain: string, c: string, probe?: string, recover?: boolean) => void;
}) {
  const [recover, change] = useState(true);
  const observation = l.events.findLast(
    (e) =>
      e.kind === "started" &&
      e.detail.workflow?.domain === "observations" &&
      e.detail.workflow.steps?.length,
  )?.detail.workflow;
  const [target, setTarget] = useState(
    observation ? "observations" : "education",
  );
  const lastStart = l.events.findLastIndex((e) => e.kind === "started");
  const recent = lastStart >= 0 ? l.events.slice(lastStart) : [];
  const incidents = recent.filter(
    (e) => e.kind === "network" && e.detail.response !== "accepted",
  );
  const verifications = recent.filter(
    (e) => e.kind === "verification" && !e.detail.accepted,
  );
  const recovery = recent.find((e) => e.kind === "recovery");
  const replacement =
    recovery &&
    recent.find((e) => e.kind === "discovery" && e.index > recovery.index);
  const test = l.events.findLast((e) => e.kind === "quantum")?.detail;
  const locked =
    !!l.busy ||
    l.disconnected ||
    l.status!.current?.state === "running" ||
    l.status!.current?.state === "waiting_for_capability";
  return (
    <aside className="glass panel arena">
      <h3>
        <ShieldAlert />
        Attack scenarios
      </h3>
      <label>
        Target assignment
        <select
          aria-label="Attack target"
          disabled={locked}
          value={target}
          onChange={(e) => setTarget(e.target.value)}
        >
          {observation && (
            <option value="observations">{observation.prompt}</option>
          )}
          <option value="education">Education example</option>
          <option value="finance">Finance example</option>
        </select>
      </label>
      <small>
        The sandbox selects an eligible worker for the first capability. The
        bad-work trial assigns that step to a test adversary before normal
        recovery.
      </small>
      {(incidents.length > 0 || verifications.length > 0) && (
        <div className="findings" aria-live="polite">
          {incidents.map(({ hash, detail: d }) => {
            const hasScores = d.before?.score != null && d.after?.score != null;
            const before = hasScores ? Number(d.before.score.toFixed(2)) : 0;
            const after = hasScores ? Number(d.after.score.toFixed(2)) : 0;
            const delta = formatDelta(before, after);
            const badWork = d.response === "evidence failed verification";
            const submitted = d.message?.payload;
            const parts = d.signature_checks;
            return (
              <div className="findingRow" key={hash}>
                <b>
                  {displayName(d.actor, l.status!.agents)} · {d.response}
                </b>
                <small className="attrNote">
                  Action: <code>{d.message?.header?.action}</code> ·
                  Attribution: {d.attribution || "unknown"}
                </small>
                {hasScores && (
                  <div className="repOutcome">
                    <span>
                      {displayName(d.target, l.status!.agents)} trust · {before}{" "}
                      → {after}
                    </span>
                    <span className={"delta " + delta.cls}>{delta.label}</span>
                  </div>
                )}
                <small>
                  Transport account {d.actor} · claimed sender{" "}
                  {d.message.header.sender} · target {d.target}
                </small>
                {d.actor_before && (
                  <small>
                    Transport trust {d.actor_before.score.toFixed(2)} →{" "}
                    {d.actor_after.score.toFixed(2)}
                  </small>
                )}
                {parts && (
                  <p>
                    Against {d.claimed_identity} · Ed25519{" "}
                    {parts.ed25519 ? "valid" : "invalid"} · ML-DSA-65{" "}
                    {parts.ml_dsa_65 ? "valid" : "invalid"}
                  </p>
                )}
                {d.message.header.action === "review" && (
                  <p>Submitted review · {JSON.stringify(submitted)}</p>
                )}
                {badWork && submitted && (
                  <div className="diffBox">
                    <div>
                      <span>Submitted false evidence</span>
                      <code>{JSON.stringify(submitted)}</code>
                    </div>
                    <div>
                      <span>Independent verifier</span>
                      <code>{JSON.stringify(d.reference)}</code>
                      <small>Input hash {d.source_hash}</small>
                    </div>
                  </div>
                )}
                <details className="techProof">
                  <summary>Technical proof (signed envelope)</summary>
                  <pre>
                    {JSON.stringify(
                      {
                        header: d.message?.header,
                        policy: d.message?.signature?.policy,
                        response: d.response,
                        attribution: d.attribution,
                      },
                      null,
                      2,
                    )}
                  </pre>
                </details>
              </div>
            );
          })}
          {incidents.length === 0 &&
            verifications.map(({ hash, detail: d }) => {
              const before = Number(d.before.score.toFixed(2));
              const after = Number(d.after.score.toFixed(2));
              const delta = formatDelta(before, after);
              return (
                <div className="findingRow" key={hash}>
                  <b>{displayName(d.agent, l.status!.agents)} · rejected</b>
                  <div className="repOutcome">
                    <span>
                      {displayName(d.agent, l.status!.agents)} trust · {before}{" "}
                      → {after}
                    </span>
                    <span className={"delta " + delta.cls}>{delta.label}</span>
                  </div>
                </div>
              );
            })}
          {recovery && (
            <small className="recoveryNote">
              TrustGuard excluded{" "}
              {displayName(recovery.detail.excluded, l.status!.agents)}.{" "}
              {replacement
                ? replacement.detail.selected
                  ? "Selected " +
                    displayName(replacement.detail.selected, l.status!.agents) +
                    "."
                  : "No eligible replacement."
                : "Seeking replacement…"}
            </small>
          )}
        </div>
      )}
      {scenarios.map(([label, probe, copy], i) => {
        const Icon = [Glasses, Users, UserRoundX][i];
        return (
          <div key={probe}>
            <button
              className="attack"
              disabled={locked}
              onClick={() =>
                start(
                  target,
                  target === "finance" ? "mismatch" : "standard",
                  probe,
                  recover,
                )
              }
            >
              <Icon />
              <span>
                {label}
                <small>{copy}</small>
              </span>
              <Play />
            </button>
            {i === 2 && (
              <label>
                <input
                  type="checkbox"
                  checked={recover}
                  onChange={(e) => change(e.target.checked)}
                />{" "}
                Allow a replacement worker
              </label>
            )}
          </div>
        );
      })}
      <h4>Quantum Passport</h4>
      <button
        className="attack"
        disabled={locked}
        onClick={() => l.act("quantum", () => l.cmd({ op: "quantum" }))}
      >
        <Fingerprint />
        <span>
          Classical key test
          <small>Sign changed data with only the test Ed25519 key.</small>
        </span>
        <Play />
      </button>
      {test && (
        <p className="response">
          Ed25519 {test.ed25519 ? "passed" : "failed"} · ML-DSA-65{" "}
          {test.ml_dsa_65 ? "passed" : "failed"} ·{" "}
          {test.accepted ? "Accepted" : "Rejected"}
        </p>
      )}
      {l.busy === "start" && <p>Connecting test workers…</p>}
      {l.status!.current && <Result current={l.status!.current} />}
    </aside>
  );
}
function Receipts({ l }: { l: Live }) {
  const runs = l.events
    .filter(
      (e) =>
        e.kind === "started" &&
        !(
          l.status!.current?.state === "running" &&
          e.detail.id === l.status!.current.id
        ),
    )
    .reverse();
  const [id, select] = useState(""),
    [view, show] = useState<Data>(),
    [validation, report] = useState<Data>(),
    [replayPair, setReplayPair] = useState<{ raw: string; pin: string } | null>(
      null,
    );
  const run = id || runs[0]?.detail.id;
  useEffect(() => {
    show(undefined);
    report(undefined);
    if (!run) return;
    let keep = true;
    void l
      .cmd({ op: "receipt", run }, true)
      .then((raw) => {
        if (keep) show({ raw, ...JSON.parse(raw) });
      })
      .catch(() => {
        if (keep) show({ error: true });
      });
    return () => {
      keep = false;
    };
  }, [run]);
  const verify = (tamper: boolean) =>
    l.act("verify", async () =>
      report(await l.cmd({ op: "verify", run, tamper })),
    );
  return (
    <div className="receiptStack">
      <div className="receiptPage">
        <aside className="glass panel">
          <h3>
            <ScrollText />
            Mission archive
          </h3>
          <p>Signed receipts from this sandbox</p>
          {runs.map((e) => (
            <button
              key={e.hash}
              className="record"
              aria-pressed={run === e.detail.id}
              disabled={!!l.busy}
              onClick={() => select(e.detail.id)}
            >
              <span>
                {e.detail.workflow.domain} ·{" "}
                {e.detail.probe ||
                  e.detail.workflow.case ||
                  e.detail.workflow.prompt}
                <code>{e.detail.id.slice(0, 12)}</code>
              </span>
              <ChevronRight />
            </button>
          ))}
          {!runs.length && (
            <p>Finish a mission to collect its signed receipt.</p>
          )}
          <h4>Local benchmark</h4>
          <small>{__PASSPORT_BENCH__.context}</small>
          <table>
            <thead>
              <tr>
                <th>Recorded operation</th>
                <th>Median</th>
                <th>p95</th>
              </tr>
            </thead>
            <tbody>
              {__PASSPORT_BENCH__.records.map((row) => (
                <tr key={row[0]}>
                  {row.map((x) => (
                    <td key={x}>{x}</td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
          <small>Saved measurements from PASSPORT.md</small>
        </aside>
        <section className="glass panel document">
          {view?.error ? (
            <p role="alert">
              Could not load the receipt. Reopen Trust Receipts to retry.
            </p>
          ) : view ? (
            <>
              <h3>
                <ShieldCheck />
                Signed Trust Receipt
              </h3>
              <code>{view.summary.id}</code>
              <Result current={view.summary} />
              <p>Algorithm policy · {view.signature.policy}</p>
              <div className="tools">
                <button
                  className="primary"
                  disabled={!!l.busy}
                  onClick={() => verify(false)}
                >
                  Verify original
                </button>
                <button disabled={!!l.busy} onClick={() => verify(true)}>
                  <Copy />
                  Tamper with copy
                </button>
                <button onClick={() => l.download(run + ".json", view.raw)}>
                  <Download />
                  Download JSON
                </button>
                <button onClick={() => l.download(run + ".pub", l.authority)}>
                  Public pin
                </button>
                <button
                  onClick={() =>
                    setReplayPair({ raw: view.raw, pin: l.authority })
                  }
                >
                  <Play />
                  Trust Replay
                </button>
              </div>
              <p role="status">
                {validation && validation.run === run
                  ? (validation.tampered ? "Modified copy" : "Original") +
                    " · " +
                    (validation.verified ? "Verified" : "Rejected")
                  : "Awaiting verification"}
              </p>
              <details>
                <summary>Source evidence hashes</summary>
                <pre>{JSON.stringify(view.summary.sources, null, 2)}</pre>
              </details>
              <details>
                <summary>Hash chain · {view.events.length} events</summary>
                {view.events.map((e: EventRow) => (
                  <p key={e.hash}>
                    {describe(e)}
                    <code>
                      {e.previous} → {e.hash}
                    </code>
                  </p>
                ))}
              </details>
              <details>
                <summary>Signature evidence</summary>
                <pre>{JSON.stringify(view.signature, null, 2)}</pre>
              </details>
              <details>
                <summary>Offline CLI verification</summary>
                <p>
                  Place the separately trusted pin and the unchanged JSON in the
                  same folder.
                </p>
                <code>
                  enishi verify {run}.json --key (Get-Content -Raw .\\{run}.pub)
                </code>
              </details>
            </>
          ) : (
            <div className="blank">
              <Knot />
              <h2>{run ? "Reading receipt…" : "No receipt selected"}</h2>
              <p>
                Terminal missions include the evidence, decisions and a signed
                event chain.
              </p>
            </div>
          )}
        </section>
      </div>
      <TrustReplay initialRaw={replayPair?.raw} initialPin={replayPair?.pin} />
    </div>
  );
}

function VacancyBanner({ l }: { l: Live }) {
  const cur = l.status!.current;
  const cap =
    cur.waiting_for || cur.vacancy?.missing_capability || "capability";
  const [invite, setInvite] = useState<Data | null>(null);
  const [copied, setCopied] = useState(false);
  const issue = () =>
    l.act("open_invite", async () => {
      const res = await l.cmd({
        op: "open_invite",
        allowed_capabilities: [cap],
      });
      setInvite(res);
      setCopied(false);
    });
  const cliCmd = invite
    ? `echo ${invite.ticket} | enishi join --url ${window.location.origin} --session ${l.id} --name "Specialist Agent" --owner "team-recruit" --capabilities ${cap}`
    : "";
  return (
    <div className="vacancyBar" role="status">
      <div className="row vacancyHead">
        <div>
          <span className="pill warn">WAITING_FOR_CAPABILITY</span>{" "}
          <b>
            Missing verified capability: <code>{cap}</code>
          </b>{" "}
          <small>
            Private sandbox vacancy · {cur.remaining_secs ?? 0}s left · Zero LLM
            retries; resumes automatically upon enrollment attestation or
            heartbeat.
          </small>
        </div>
        <div className="tools">
          <button
            className="secondaryBtn"
            disabled={!!l.busy || l.disconnected}
            onClick={issue}
          >
            Generate invite for {cap}
          </button>
          <button className="stopDanger" onClick={() => l.stop(cur.id)}>
            <Square />
            STOP
          </button>
        </div>
      </div>
      {invite && (
        <div className="ticketOut">
          <small>
            Single-use ticket ({invite.expires_in_secs}s TTL) scoped strictly to{" "}
            <code>{cap}</code>:
          </small>
          <code>{cliCmd}</code>
          <button
            className="link"
            onClick={() => {
              navigator.clipboard?.writeText(cliCmd).catch(() => {});
              setCopied(true);
            }}
          >
            <Copy /> {copied ? "Copied CLI command" : "Copy CLI command"}
          </button>
        </div>
      )}
    </div>
  );
}

function App() {
  const l = useLive(),
    [tab, go] = useState(0),
    [inspect, pick] = useState(""),
    [missionDomain, setMissionDomain] = useState("education"),
    [missionFixture, setMissionFixture] = useState("standard"),
    [aiMode, setAiMode] = useState<"auto" | "live-ai" | "offline">("auto"),
    [reduce, toggle] = useState(
      matchMedia("(prefers-reduced-motion: reduce)").matches,
    );
  const running = l.status?.current?.state === "running";
  const waiting = l.status?.current?.state === "waiting_for_capability";
  const ready = l.status && l.catalog;
  function start(
    domain: string,
    fixture: string,
    probe?: string,
    recover = true,
    useAi = false,
    demoToken?: string,
    waitSecs = 0,
  ) {
    void l.act("start", async () => {
      const data =
        domain === "observations"
          ? l.events.findLast(
              (e) =>
                e.kind === "started" &&
                e.detail.workflow?.domain === "observations" &&
                e.detail.workflow.steps?.length,
            )?.detail.workflow
          : null;
      const group = domain === "finance" ? "Finance" : "Education";
      const roles = data
        ? []
        : Object.keys(l.catalog!.roles).filter(
            (r) =>
              l.catalog!.roles[r].group === group &&
              (!probe || l.status!.workers[r].state !== "OFFLINE"),
          );
      if (probe === "impersonation") roles.push("rogue");
      if (probe === "fake-reviews") roles.push("fan1", "fan2");
      if (probe === "bad-work") {
        if (l.status!.agents.abacus?.reputation.score < 40)
          throw new Error(
            "The rogue worker is below the trust floor. Use a new sandbox to retry.",
          );
        roles.push("abacus");
        if (!recover) {
          const slot =
            data?.steps[0].capability ??
            (domain === "finance" ? "po" : "assessment");
          for (const [role, agent] of Object.entries<Data>(l.status!.agents)) {
            if (
              role !== "abacus" &&
              agent.profile.verified_capabilities.includes(slot) &&
              agent.profile.available
            ) {
              if (roles.includes(role)) roles.splice(roles.indexOf(role), 1);
              await l.cmd({ op: "switch", role, on: false });
            }
          }
        }
      }
      await l.enable(roles);
      if (data) {
        await l.cmd({
          op: "mission",
          prompt: data.prompt,
          evidence: data.evidence,
          probe,
        });
        return;
      }
      await l.cmd({
        op: "start",
        workflow: { domain, case: fixture },
        probe,
        use_ai: useAi,
        wait_secs: probe ? 0 : waitSecs,
        ...(demoToken ? { demo_token: demoToken } : {}),
      });
    });
  }
  function reset() {
    if (
      ready &&
      !confirm(
        "Close this sandbox and discard its in-memory history? Download any receipts first.",
      )
    )
      return;
    pick("");
    go(0);
    l.reset();
  }
  function endNow() {
    if (
      ready &&
      !confirm(
        "End this sandbox session and stop all its workers? Download any receipts first.",
      )
    )
      return;
    pick("");
    go(0);
    void l.endSession();
  }
  const online = ready
    ? Object.values<Data>(l.status!.workers).filter((x) => x.state === "ONLINE")
        .length
    : 0;
  const enrolledCount = ready ? Object.keys(l.status!.agents).length : 0;
  const verifiedCapsCount = ready
    ? Object.values<Data>(l.status!.agents).reduce(
        (sum, a) => sum + (a.profile?.verified_capabilities?.length || 0),
        0,
      )
    : 0;
  const runsCount = l.events.filter((e) => e.kind === "terminal").length;
  const blockedCount = l.events.filter(
    (e) => e.kind === "network" && e.detail.response !== "accepted",
  ).length;
  const aiStatus = l.status?.reasoning_status;
  const defaultUseAi =
    aiMode === "live-ai" ||
    (aiMode === "auto" && !!aiStatus?.hosted_ai_enabled);
  return (
    <div className={reduce ? "reduced" : ""}>
      <header>
        <div className="bar">
          <button
            className="brand"
            aria-label="ENISHI network"
            onClick={() => go(0)}
          >
            <Knot />
            ENISHI
          </button>
          <nav>
            {tabs.map((label, i) => {
              const Icon = icons[i];
              return (
                <button
                  key={label}
                  aria-current={tab === i ? "page" : undefined}
                  onClick={() => go(i)}
                >
                  <Icon />
                  {label}
                </button>
              );
            })}
          </nav>
          <div className="headRight">
            <span className="live">
              <i />
              {l.disconnected
                ? "Disconnected"
                : ready
                  ? "Sandbox live"
                  : "Connecting"}
            </span>
            <button
              className="icon"
              title="Reduced motion"
              aria-label="Reduced motion"
              aria-pressed={reduce}
              onClick={() => toggle(!reduce)}
            >
              {reduce ? <Pause /> : <AudioLines />}
            </button>
          </div>
        </div>
      </header>
      <main key={l.epoch}>
        <div className="row heading">
          <div>
            <h1>
              {
                [
                  "Network observatory",
                  "Live mission",
                  "Attack arena",
                  "Trust receipts",
                ][tab]
              }
            </h1>
            <div className="meta">
              {ready && (
                <>
                  <span>
                    Sandbox <code>{l.id.slice(0, 8)}</code>
                    {l.resumed ? " · resumed" : ""}
                  </span>
                  <span>
                    {aiStatus?.mode === "offline-fallback"
                      ? "Offline fallback"
                      : aiStatus?.mode === "live-ai"
                        ? `LIVE AI · ${aiStatus.provider_name} · ${aiStatus.model}`
                        : aiStatus?.hosted_ai_enabled
                          ? `LIVE AI default · ${aiStatus.provider_name} · ${aiStatus.model}`
                          : "Offline deterministic"}
                  </span>
                  <span>{online} online</span>
                  <span>
                    Idle TTL {Math.ceil((l.status!.idle_timeout_secs || 900) / 60)}m · in-memory
                  </span>
                </>
              )}
            </div>
          </div>
          <div className="tools">
            {ready && (
              <button
                className="secondaryBtn"
                disabled={!!l.busy}
                onClick={endNow}
              >
                <Square />
                End session
              </button>
            )}
            <button disabled={!!l.busy} onClick={reset}>
              <RefreshCw />
              New sandbox
            </button>
          </div>
        </div>
        {ready && (
          <div className="statsStrip" aria-label="Platform statistics">
            <div>
              <b>{enrolledCount}</b>
              <small>Enrolled</small>
            </div>
            <div>
              <b>{verifiedCapsCount}</b>
              <small>Verified caps</small>
            </div>
            <div>
              <b>{online}</b>
              <small>Online</small>
            </div>
            <div>
              <b>{runsCount}</b>
              <small>Missions</small>
            </div>
            <div>
              <b className={blockedCount > 0 ? "alert" : ""}>{blockedCount}</b>
              <small>Blocked</small>
            </div>
          </div>
        )}
        {ready && tab === 0 && (
          <CommandComposer l={l} useAi={defaultUseAi} demoToken="" />
        )}
        {waiting && <VacancyBanner key={l.status!.current.waiting_for} l={l} />}
        {running && (
          <div className="stopbar" role="status">
            <span>
              Mission active ·{" "}
              {l
                .status!.current.awaiting.map((r: string) =>
                  displayName(r, l.status!.agents),
                )
                .join(", ")}
            </span>
            <button onClick={() => l.stop(l.status!.current.id)}>
              <Square />
              STOP
            </button>
          </div>
        )}
        {l.error && (
          <div className="problem" role="alert">
            {l.error}
            <button className="icon" aria-label="Dismiss" onClick={l.dismiss}>
              <X />
            </button>
          </div>
        )}
        {!ready ? (
          <div className="blank">
            <Knot />
            <h2>
              {l.sessionEnded
                ? "Sandbox session ended"
                : l.error
                  ? "Sandbox unavailable"
                  : "Opening isolated sandbox…"}
            </h2>
            {l.sessionEnded && (
              <>
                <p>
                  Workers were stopped and the session cookie was cleared. Start
                  a fresh sandbox whenever you are ready.
                </p>
                <button className="primary" onClick={reset}>
                  <RefreshCw />
                  Open new sandbox
                </button>
              </>
            )}
          </div>
        ) : (
          <>
            {tab === 3 ? (
              <Receipts l={l} />
            ) : (
              <div className="layout">
                <Plot live={l} inspect={pick} />
                <div className="rail" key={tab}>
                  {tab === 0 ? (
                    <Roster live={l} inspect={pick} go={() => go(1)} />
                  ) : tab === 1 ? (
                    <Mission
                      l={l}
                      domain={missionDomain}
                      choose={setMissionDomain}
                      fixture={missionFixture}
                      pick={setMissionFixture}
                      aiMode={aiMode}
                      setAiMode={setAiMode}
                      start={start}
                    />
                  ) : (
                    <Arena l={l} start={start} />
                  )}
                </div>
                <div className="lowerStack">
                  {tab === 0 && (
                    <>
                      <Leaderboard live={l} inspect={pick} />
                      <DeveloperPortal l={l} />
                    </>
                  )}
                  {(tab === 1 || tab === 2) && (
                    <>
                      <AiTrace events={l.events} />
                      <TeamComposerPanel
                        events={l.events}
                        live={l}
                        domain={missionDomain}
                        fixture={missionFixture}
                      />
                      <DiscoveryFeed events={l.events} />
                    </>
                  )}
                  <Timeline
                    title={tab === 2 ? "Incident timeline" : "Network activity"}
                    events={l.events}
                  />
                </div>
              </div>
            )}
            {inspect && (
              <Passport role={inspect} live={l} close={() => pick("")} />
            )}
          </>
        )}
      </main>
    </div>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
