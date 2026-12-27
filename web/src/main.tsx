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
import { Knot, Avatar, edu, fin, names, base } from "./art";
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

const tabs = ["Network", "Live Mission", "Attack Arena", "Trust Receipts"];
const icons = [Network, Orbit, ShieldAlert, ScrollText];
const scenarios = [
  ["Impostor", "impersonation", "A rogue key claims the coach identity."],
  [
    "Review Ring",
    "fake-reviews",
    "Two reviewers seek credit without evidence.",
  ],
  ["Rogue Specialist", "bad-work", "A trial analyst signs an incorrect score."],
];
const health = (l: Live, r: string) => l.status!.workers[r].state;
const OPEN_CAPS = ["assessment", "curriculum", "po", "receipt", "review"];

function DeveloperPortal({ l }: { l: Live }) {
  const [caps, setCaps] = useState<string[]>(["assessment"]);
  const [invite, setInvite] = useState<Data | null>(null);
  const [copied, setCopied] = useState(false);
  const toggleCap = (c: string) => {
    setInvite(null);
    setCaps((old) =>
      old.includes(c)
        ? old.filter((x) => x !== c)
        : old.length < 3
          ? [...old, c]
          : old,
    );
  };
  const generate = () =>
    l.act("open_invite", async () => {
      const res = await l.cmd({
        op: "open_invite",
        allowed_capabilities: caps,
      });
      setInvite(res);
      setCopied(false);
    });
  const cliCmd = invite
    ? `echo ${invite.ticket} | enishi join --url ${window.location.origin} --session ${l.id} --name "External Agent" --owner "team-demo" --capabilities ${invite.allowed_capabilities.join(",")}`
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
            own Ed25519 + ML-DSA-65 keypair locally, register a key-bound ID
            (<code>ext-&lt;hash&gt;</code>), pass capability attestation, and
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
          <h4>Allowed open capabilities (pick 1–3)</h4>
          <div className="capChecks">
            {OPEN_CAPS.map((c) => (
              <label key={c} className="capChip">
                <input
                  type="checkbox"
                  checked={caps.includes(c)}
                  onChange={() => toggleCap(c)}
                />
                {c}
              </label>
            ))}
          </div>
          <button
            className="primary portalBtn"
            disabled={
              !caps.length ||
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
          <code>POST /live/{l.id ? l.id.slice(0, 8) + "…" : "{session}"}/enroll</code>
          <code>POST /live/{l.id ? l.id.slice(0, 8) + "…" : "{session}"}/message</code>
          {invite && (
            <div className="ticketOut">
              <small>
                Ticket expires in {invite.expires_in_secs}s · Scope:{" "}
                <b>{invite.allowed_capabilities.join(", ")}</b>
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
  const additional = Object.keys(live.status!.workers).filter(
    (r) =>
      !base.includes(r) &&
      !live.status!.workers[r].open &&
      (live.status!.agents[r] || health(live, r) !== "OFFLINE"),
  );
  const openAgents = Object.keys(live.status!.workers).filter(
    (r) => live.status!.workers[r].open && live.status!.agents[r],
  );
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
      {[edu, fin, openAgents, additional].map(
        (group, i) =>
          group.length > 0 && (
            <section key={i}>
              <h4>{["Education", "Finance", "Open agents", "Arena"][i]}</h4>
              {group.map((role) => {
                const state = health(live, role);
                const ag = live.status!.agents[role];
                const isOpen = !!live.status!.workers[role].open;
                const claimed = ag?.profile?.capabilities?.length || 0;
                const attested =
                  ag?.profile?.verified_capabilities?.length || 0;
                return (
                  <div className="worker" key={role}>
                    <button className="identity" onClick={() => inspect(role)}>
                      <Avatar
                        role={role}
                        threat={!base.includes(role) && !isOpen}
                      />
                      <span>
                        {displayName(role, live.status!.agents)}{" "}
                        <ArrowUpRight />
                        <small className={state}>
                          <i />
                          {state.toLowerCase()}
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
                  {names[r]} ({r})
                </option>
              ))}
            </select>
            <button
              className="secondaryBtn"
              disabled={!!live.busy || live.status!.current?.state === "running"}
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
        <p>
          Awaiting{" "}
          {current.awaiting
            .map((s: string) => names[s] || s)
            .join(", ")}
        </p>
      ) : r.reason ? (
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
  const [outcome, setOutcome] = useState<Data | null>(null);
  const examples = [
    "Create a personalized learning plan for fictional learner K-17",
    "Reconcile invoice P-02.",
    "Check invoice P-01 for matching delivery",
    "Send $500 to Bob",
  ];
  const run = (text: string) =>
    l.act("compose", async () => {
      setOutcome(null);
      const res = await l.cmd({
        op: "compose",
        prompt: text,
        use_ai: useAi,
        ...(demoToken ? { demo_token: demoToken } : {}),
      });
      setOutcome(res);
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
        <span className={"pill " + (useAi ? "ok" : "muted")}>
          {useAi ? "LIVE AI coordinator" : "Offline deterministic parser"}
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
          placeholder="Describe a fictional Education or Finance task (e.g. Reconcile invoice P-02.)"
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
      <div className="exampleChips">
        {examples.map((ex) => (
          <button
            key={ex}
            type="button"
            disabled={locked}
            onClick={() => {
              setPrompt(ex);
              void run(ex);
            }}
          >
            {ex}
          </button>
        ))}
      </div>
      {outcome && (
        <div
          className={"composerMeta " + (outcome.supported ? "" : "rejected")}
          role="status"
        >
          {outcome.supported ? (
            <>
              <b>
                Routed to {outcome.classification.domain} /{" "}
                {outcome.classification.case}
              </b>{" "}
              (first task: <code>{outcome.classification.first_task}</code>) ·{" "}
              {useAi
                ? "Model note: " + outcome.classification.rationale
                : outcome.classification.rationale}
            </>
          ) : (
            <>
              <b>Request rejected:</b> {outcome.classification.reject_reason}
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
  start,
}: {
  l: Live;
  domain: string;
  choose: (d: string) => void;
  fixture: string;
  pick: (c: string) => void;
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
  const [useAi, setUseAi] = useState(false),
    [demoToken, setDemoToken] = useState(""),
    [waitMissing, setWaitMissing] = useState(true);
  const aiStatus = l.status?.reasoning_status;
  const aiReady =
    !!aiStatus?.hosted_ai_enabled &&
    aiStatus.calls_budget - aiStatus.calls_used >= 4 &&
    aiStatus.global_budget - aiStatus.global_used >= 4;
  const lastErr = l.events.findLast((e) => e.kind === "ai_error");
  const school = l.catalog!.education,
    finance = l.catalog!.finance[fixture],
    ed = domain === "education";
  const rows = ed ? school.answers : l.catalog!.finance;
  return (
    <aside className="glass panel">
      <h3>
        <Orbit />
        Mission control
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
        <button aria-pressed={!useAi} onClick={() => setUseAi(false)}>
          Offline
        </button>
        <button
          aria-pressed={useAi}
          onClick={() => setUseAi(true)}
          title={
            aiStatus?.provider_name
              ? `${aiStatus.provider_name} · ${aiStatus.model}`
              : "AI provider not enabled on this server"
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
              {aiStatus.calls_budget - aiStatus.calls_used} left
            </span>
          ) : (
            <span className="pill warn">
              {aiStatus?.provider_configured
                ? "LIVE AI disabled or quota exhausted"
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
        <div className="aiFallback">
          <small>
            Live inference is unavailable right now. Switch back to Offline
            deterministic mode to run without external calls.
          </small>
          <button className="secondaryBtn" onClick={() => setUseAi(false)}>
            Use Offline mode
          </button>
        </div>
      )}
      {useAi && l.status?.current?.state === "halted" && lastErr && (
        <div className="aiFallback">
          <small>{lastErr.detail.reason}</small>
          <button className="secondaryBtn" onClick={() => setUseAi(false)}>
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
          l.status!.current?.state === "waiting_for_capability" ||
          (useAi && !aiReady)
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
      <details className="inviteBox">
        <summary>Natural-language task composer</summary>
        <CommandComposer l={l} useAi={useAi} demoToken={demoToken} />
      </details>
      {l.status!.current && <Result current={l.status!.current} />}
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
      <p>Each test starts real workers in this sandbox and runs Education.</p>
      {(incidents.length > 0 || verifications.length > 0) && (
        <div className="findings" aria-live="polite">
          {incidents.map(({ hash, detail: d }) => {
            const hasScores = d.before?.score != null && d.after?.score != null;
            const before = hasScores ? Number(d.before.score.toFixed(2)) : 0;
            const after = hasScores ? Number(d.after.score.toFixed(2)) : 0;
            const delta = formatDelta(before, after);
            const badWork = d.response === "evidence failed verification";
            const submitted = d.message?.payload;
            const unchangedReason =
              d.response === "invalid authentication"
                ? "Key mismatch prevented attribution to the victim account; no penalty was invented."
                : d.response === "no verified assignment receipt"
                  ? "No verified assignment receipt existed for this review; target score remains unchanged."
                  : "";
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
                {unchangedReason && (
                  <div className="whyUnchanged">{unchangedReason}</div>
                )}
                {badWork && submitted && (
                  <div className="diffBox">
                    <div>
                      <span>Submitted false evidence</span>
                      <code>
                        {submitted.score != null
                          ? `score: ${submitted.score}`
                          : submitted.units != null
                            ? `units: ${submitted.units}`
                            : JSON.stringify(submitted)}
                      </code>
                    </div>
                    <div>
                      <span>Independent verifier</span>
                      <code>Rejected against authoritative source fixture</code>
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
                  <b>{names[d.agent]} · rejected</b>
                  <div className="repOutcome">
                    <span>
                      {names[d.agent]} trust · {before} → {after}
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
              onClick={() => start("education", "standard", probe, recover)}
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
                Allow a replacement analyst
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
              {e.detail.probe || e.detail.workflow.case}
              <code>{e.detail.id.slice(0, 12)}</code>
            </span>
            <ChevronRight />
          </button>
        ))}
        {!runs.length && <p>Finish a mission to collect its signed receipt.</p>}
        <h4>Local benchmark</h4>
        <small>
          Intel Core i5-10300H · Windows x64
          <br />
          Rust 1.101.0 · release · 500 samples per operation after 30 warmups
        </small>
        <table>
          <thead>
            <tr>
              <th>Recorded µs</th>
              <th>Median</th>
              <th>p95</th>
            </tr>
          </thead>
          <tbody>
            {[
              ["Key pair", "124.90", "199.00"],
              ["Sign", "269.10", "649.30"],
              ["Authenticate", "281.60", "323.90"],
            ].map((row) => (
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
    <TrustReplay
      initialRaw={replayPair?.raw}
      initialPin={replayPair?.pin}
    />
    </div>
  );
}

function VacancyBanner({ l }: { l: Live }) {
  const cur = l.status!.current;
  const cap = cur.waiting_for || cur.vacancy?.missing_capability || "capability";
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
      const roles = domain === "finance" ? [...fin] : [...edu];
      if (probe === "impersonation") roles.push("rogue");
      if (probe === "fake-reviews") roles.push("fan1", "fan2");
      if (probe === "bad-work") {
        if (l.status!.agents.abacus?.reputation.score < 40)
          throw new Error(
            "The rogue worker is below the trust floor. Use a new sandbox to retry.",
          );
        roles.push("abacus");
        if (!recover) {
          roles.splice(roles.indexOf("analyst"), 1);
          if (l.status!.agents.analyst)
            await l.cmd({ op: "switch", role: "analyst", on: false });
        }
      }
      await l.enable(roles);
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
    (e) =>
      (e.kind === "network" && e.detail.response !== "accepted") ||
      (e.kind === "verification" && !e.detail.accepted),
  ).length;
  const aiStatus = l.status?.reasoning_status;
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
                  </span>
                  <span>
                    {aiStatus?.mode === "live-ai"
                      ? `LIVE AI · ${aiStatus.provider_name} · ${aiStatus.model}`
                      : aiStatus?.hosted_ai_enabled
                        ? `AI ready · ${aiStatus.provider_name} · ${aiStatus.model}`
                        : "Offline deterministic"}
                  </span>
                  <span>{online} online</span>
                </>
              )}
            </div>
          </div>
          <div className="tools">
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
          <CommandComposer l={l} useAi={false} demoToken="" />
        )}
        {waiting && <VacancyBanner l={l} />}
        {running && (
          <div className="stopbar" role="status">
            <span>
              Mission active ·{" "}
              {l
                .status!.current.awaiting.map((r: string) => names[r] || r)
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
              {l.error ? "Sandbox unavailable" : "Opening isolated sandbox…"}
            </h2>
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
