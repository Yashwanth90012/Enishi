import { useEffect, useState, useRef } from "react";
import {
  Activity,
  ArrowUpRight,
  ChevronDown,
  Expand,
  Shrink,
  ShieldCheck,
  X,
  ScanLine,
} from "lucide-react";
import { Avatar, base, names, Instrument, Knot } from "./art";
import { Live, EventRow, Data } from "./runtime";
export const score = (n: number) => Number(n.toFixed(2));
const xy: Record<string, number[]> = {
  coach: [32, 21],
  analyst: [14, 50],
  specialist: [32, 79],
  fin: [68, 21],
  supply: [86, 50],
  dock: [68, 79],
  network: [50, 50],
  rogue: [50, 12],
  abacus: [50, 88],
  fan1: [10, 17],
  fan2: [90, 17],
};
export function displayName(
  role: string,
  agents?: Record<string, Data>,
): string {
  return agents?.[role]?.profile?.name || names[role] || role;
}
function nodePos(role: string, openIndex: number, openCount: number): number[] {
  if (xy[role]) return xy[role];
  const angle = -Math.PI / 2 + (openIndex * 2 * Math.PI) / Math.max(openCount, 1);
  return [50 + Math.cos(angle) * 41, 50 + Math.sin(angle) * 39];
}
export function describe({ kind, detail: d }: EventRow) {
  const who =
    d.profile?.name ||
    names[d.role || d.actor || d.agent || d.profile?.id] ||
    d.role ||
    d.actor ||
    d.agent ||
    "Worker";
  switch (kind) {
    case "started":
      return d.workflow.domain + " mission started";
    case "ONLINE":
    case "OFFLINE":
    case "FAILED":
    case "ENROLLING":
      return who + " · " + kind.toLowerCase();
    case "assignment":
      return who + " assigned " + d.task;
    case "registration":
      return who + " · both signatures verified";
    case "attestation":
      return (
        who +
        " · " +
        d.capability +
        " " +
        (d.passed ? "attested" : "attestation failed")
      );
    case "network":
      return (
        who +
        " · " +
        d.message.header.action +
        " · " +
        d.response +
        (d.response !== "accepted"
          ? " · " +
            names[d.target] +
            " " +
            score(d.before.score) +
            " → " +
            score(d.after.score)
          : "")
      );
    case "verification":
      return (
        who +
        " · " +
        (d.accepted ? "verified" : "rejected") +
        " · " +
        score(d.before.score) +
        " → " +
        score(d.after.score)
      );
    case "recovery":
      return "TrustGuard excluded " + names[d.excluded];
    case "discovery":
      return "Discovery · " + (names[d.selected] || "No eligible worker");
    case "terminal":
      return (
        "Mission " + d.state + " · " + (d.result.decision || d.result.reason)
      );
    case "quantum":
      return "Classical-only test · " + (d.accepted ? "accepted" : "rejected");
    case "ai_call":
      return (
        who +
        " · " +
        d.stage +
        " · " +
        d.model +
        " · " +
        d.latency_ms +
        "ms · " +
        (d.verified ? "verified" : "rejected")
      );
    case "ai_error":
      return who + " · AI error · " + d.reason;
    default:
      return kind;
  }
}
export function Timeline({
  events,
  title = "Network activity",
}: {
  events: EventRow[];
  title?: string;
}) {
  const [all, setAll] = useState(false);
  return (
    <section className="glass timeline">
      <div className="row">
        <h3>
          <Activity />
          {title}
        </h3>
        <button
          className="link"
          onClick={() => setAll(!all)}
          aria-expanded={all}
        >
          {events.length} events <ChevronDown className={all ? "flip" : ""} />
        </button>
      </div>
      {!events.length ? (
        <p className="empty">Waiting for the first agent to connect.</p>
      ) : (
        <div className={all ? "scroll tall" : "scroll"}>
          {events
            .slice()
            .reverse()
            .map((e) => (
              <details key={e.hash} className={isThreat(e) ? "threat" : ""}>
                <summary>
                  <code>#{String(e.index + 1).padStart(3, "0")}</code>
                  <i />
                  {describe(e)}
                  <ChevronDown />
                </summary>
                <pre>{JSON.stringify(e.detail, null, 2)}</pre>
              </details>
            ))}
        </div>
      )}
    </section>
  );
}
function isThreat(e: EventRow) {
  return (
    (e.kind === "network" && e.detail.response !== "accepted") ||
    (e.kind === "verification" && !e.detail.accepted) ||
    e.kind === "ai_error" ||
    (e.kind === "ai_call" && !e.detail.verified)
  );
}
export function AiTrace({ events }: { events: EventRow[] }) {
  const rows = events.filter(
    (e) => e.kind === "ai_call" || e.kind === "ai_error",
  );
  if (!rows.length) return null;
  return (
    <section className="glass discovery aiTrace">
      <div className="row">
        <h3>
          <Activity />
          LIVE AI collaboration trace
        </h3>
        <small>
          {rows.filter((r) => r.kind === "ai_call").length} model calls
        </small>
      </div>
      <div className="discGrid aiList">
        {rows.map((e) => {
          const d = e.detail;
          const isErr = e.kind === "ai_error";
          return (
            <div
              key={e.hash}
              className={
                "discRow aiRow " +
                (isErr || !d.verified ? "rejected" : "chosen")
              }
            >
              <div>
                <b>
                  {names[d.actor] || d.actor} · {d.stage}
                </b>
                <small>
                  {d.provider} · {d.model}
                  {!isErr && (
                    <>
                      {" "}
                      · {d.latency_ms} ms · {d.prompt_tokens}→
                      {d.completion_tokens} tok
                    </>
                  )}
                </small>
                <p className="aiSummary">
                  {isErr
                    ? d.reason
                    : d.verified_summary || d.summary}
                </p>
                {!isErr && d.model_explanation && (
                  <small className="unverifiedNote">
                    <b>Unverified model note:</b> {d.model_explanation}
                  </small>
                )}
                {!isErr && d.prose_warning && (
                  <small className="proseWarn">{d.prose_warning}</small>
                )}
              </div>
              <div className="discRight">
                <span
                  className={"pill " + (isErr || !d.verified ? "no" : "ok")}
                >
                  {isErr
                    ? "error"
                    : d.verified
                      ? "verified"
                      : "rejected"}
                </span>
              </div>
            </div>
          );
        })}
      </div>
    </section>
  );
}
export function Plot({
  live,
  inspect,
}: {
  live: Live;
  inspect: (r: string) => void;
}) {
  const [wide, expand] = useState(false);
  const { events, status } = live;
  const workers = status!.workers,
    agents = status!.agents;
  const connected = Object.values<Data>(workers).filter(
    (w) => w.state === "ONLINE",
  ).length;
  const recent = events.slice(
    events.findLastIndex((e) => e.kind === "started"),
  );
  const traffic = recent.filter((e) => e.kind === "network");
  const attackers = events
    .filter((e) => e.kind === "network" && isThreat(e))
    .map((e) => e.detail.actor);
  const roles = [
    ...base,
    ...Object.keys(workers).filter(
      (r) =>
        !base.includes(r) &&
        (workers[r].state === "ONLINE" ||
          workers[r].open ||
          attackers.includes(r)),
    ),
  ];
  const openRoles = roles.filter((r) => !xy[r]);
  const posOf = (r: string) =>
    nodePos(r, openRoles.indexOf(r), openRoles.length);
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (e.key === "Escape") expand(false);
    }
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);
  return (
    <section className={"plot glass " + (wide ? "wide" : "")}>
      <div className="row plotTitle">
        <h3>
          <ScanLine />
          Live trust graph
        </h3>
        <button
          className="icon"
          title={wide ? "Collapse graph" : "Expand graph"}
          aria-label={wide ? "Collapse graph" : "Expand graph"}
          onClick={() => expand(!wide)}
        >
          {wide ? <Shrink /> : <Expand />}
        </button>
      </div>
      <div className="field">
        <Instrument />
        <div className="hub" title="ENISHI network">
          <Knot />
        </div>
        <svg
          className="edges"
          viewBox="0 0 100 100"
          preserveAspectRatio="none"
          aria-hidden
        >
          {traffic.map((e) => {
            const a = posOf(e.detail.actor),
              b = posOf(e.detail.message.header.recipient);
            if (!a || !b) return null;
            const path =
              "M" +
              a.join(" ") +
              " Q" +
              ((a[0] + b[0]) / 2 + 6) +
              " " +
              ((a[1] + b[1]) / 2 - 7) +
              " " +
              b.join(" ");
            return (
              <g
                key={e.hash}
                className={
                  (isThreat(e) ? "broken" : "sent") +
                  (performance.now() - (e.arrived || 0) > 1300 ? " old" : "")
                }
              >
                <path
                  d={path}
                  fill="none"
                  vectorEffect="non-scaling-stroke"
                  strokeWidth="1.6"
                />
                <path
                  className="packet"
                  d={path}
                  fill="none"
                  strokeWidth=".55"
                  strokeLinecap="round"
                  pathLength="100"
                />
              </g>
            );
          })}
        </svg>
        {roles.map((role) => {
          const state = workers[role].state,
            agent = agents[role],
            danger = attackers.includes(role),
            label = displayName(role, agents),
            pt = posOf(role);
          return (
            <button
              key={role}
              style={{ left: pt[0] + "%", top: pt[1] + "%" }}
              className={
                "node " +
                state +
                (danger ? " threat" : "") +
                (!base.includes(role) ? " enemy" : "") +
                (workers[role].open ? " openAgent" : "")
              }
              onClick={() => inspect(role)}
              aria-label={"Inspect " + label}
            >
              <span className="nodeBody">
                <Avatar role={role} threat={danger} />
                <i />
              </span>
              <span className="tag">
                {label}
                {agent && <b>{score(agent.reputation.score)}</b>}
              </span>
            </button>
          );
        })}
      </div>
      <div className="legend">
        <span>
          <i />
          {connected} online
        </span>
        <span>
          <i className="idle" />
          Offline
        </span>
        <span>
          <i className="wire" />
          Signed message
        </span>
      </div>
    </section>
  );
}
export function Switch({ role, live }: { role: string; live: Live }) {
  const state = live.status!.workers[role].state,
    on = state === "ONLINE";
  return (
    <button
      role="switch"
      type="button"
      className="switch"
      aria-label={names[role]}
      aria-checked={on}
      disabled={
        !!live.busy ||
        state === "ENROLLING" ||
        live.disconnected ||
        (!on && live.status!.current?.state === "running")
      }
      onClick={() =>
        live.act(role, async () => {
          if (on) await live.cmd({ op: "switch", role, on: false });
          else await live.enable([role]);
        })
      }
    >
      <span />
    </button>
  );
}
export function DiscoveryFeed({ events }: { events: EventRow[] }) {
  const rows = events.filter((e) => e.kind === "discovery").slice(-3).reverse();
  if (!rows.length) return null;
  return (
    <section className="glass discovery">
      <div className="row">
        <h3>
          <ScanLine />
          Autonomous discovery
        </h3>
        <small>{rows.length} recent decision{rows.length === 1 ? "" : "s"}</small>
      </div>
      {rows.map((e) => {
        const d = e.detail;
        return (
          <div className="discBlock" key={e.hash}>
            <div className="row discHead">
              <b>
                Task: <code>{d.task}</code> →{" "}
                <span className={d.selected ? "jade" : "alert"}>
                  {d.selected ? names[d.selected] || d.selected : "No eligible partner"}
                </span>
              </b>
              <small>{d.rule}</small>
            </div>
            <div className="discGrid">
              {(d.candidates || []).map((c: Data) => {
                const chosen = c.reason === "selected";
                return (
                  <div
                    key={c.id}
                    className={"discRow " + (chosen ? "chosen" : "rejected")}
                  >
                    <div>
                      <b>{names[c.id] || c.name || c.id}</b>
                      <small>
                        {c.attested ? "Attested" : "Unverified"} ·{" "}
                        {c.available ? "Online" : "Offline"} ·{" "}
                        {(c.permissions || []).join(", ") || "No perms"}
                      </small>
                    </div>
                    <div className="discRight">
                      <span className="discScore">{score(c.score)}</span>
                      <span className={"pill " + (chosen ? "ok" : "no")}>
                        {c.reason}
                      </span>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        );
      })}
    </section>
  );
}
export function Passport({
  role,
  live,
  close,
}: {
  role: string;
  live: Live;
  close: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    dialog.current?.showModal();
  }, []);
  const m = live.status!.agents[role],
    w = live.status!.workers[role],
    p = m?.profile;
  const reg = live.events.findLast(
    (e) => e.kind === "registration" && e.detail.profile.id === role,
  );
  const history = live.events.filter(
    (e) => e.kind === "verification" && e.detail.agent === role,
  );
  const verifiedCaps: string[] = p?.verified_capabilities || [];
  const danger =
    !base.includes(role) ||
    live.events.some(
      (e) => e.kind === "network" && isThreat(e) && e.detail.actor === role,
    );
  return (
    <dialog
      className="passport glass"
      ref={dialog}
      onCancel={close}
      onClick={(e) => {
        if (e.target === dialog.current) close();
      }}
    >
      <div className="pad">
        <div className="row">
          <h3>
            <ShieldCheck />
            Agent Profile &amp; Trust Passport
          </h3>
          <button className="icon" onClick={close} aria-label="Close passport">
            <X />
          </button>
        </div>
        <div className="foil">
          <Avatar role={role} threat={danger} />
          <div>
            <h2>{displayName(role, live.status!.agents)}</h2>
            <small>
              {w.state} {p && " · " + p.owner}
            </small>
          </div>
          <span className={"pill " + (w.state === "ONLINE" ? "ok" : "muted")}>
            {w.state}
          </span>
        </div>
        {m ? (
          <>
            <div className="pairs">
              {[
                ["Key-bound ID", p.id],
                ["Owner", p.owner],
                ["Trust score", score(m.reputation.score)],
                ["Permissions", p.permissions.join(", ") || "None"],
                [
                  "Last heartbeat",
                  w.last
                    ? new Date(w.last * 1000).toLocaleTimeString()
                    : "Waiting",
                ],
                [
                  "Ed25519",
                  reg?.detail.ed25519 ? "Verified" : "Awaiting enrollment",
                ],
                [
                  "ML-DSA-65",
                  reg?.detail.ml_dsa_65 ? "Verified" : "Awaiting enrollment",
                ],
              ].map(([k, v]) => (
                <div className="row" key={k}>
                  <span>{k}</span>
                  <b>{v}</b>
                </div>
              ))}
            </div>
            <h3>Capabilities</h3>
            <div className="capList">
              {(p.capabilities || []).length === 0 ? (
                <small>None claimed</small>
              ) : (
                p.capabilities.map((cap: string) => {
                  const ok = verifiedCaps.includes(cap);
                  return (
                    <span key={cap} className={"pill " + (ok ? "ok" : "warn")}>
                      {cap} · {ok ? "Verified" : "Unverified"}
                    </span>
                  );
                })
              )}
            </div>
            <p>Public fingerprint</p>
            <code>{p.fingerprint}</code>
            <h3>Verified work history</h3>
            {history.map((e) => (
              <p key={e.hash}>
                {e.detail.task.split("/").pop()} · {describe(e)}
              </p>
            ))}
            {!history.length && <p>No assessed work yet.</p>}
          </>
        ) : (
          <p>
            This worker has not enrolled yet. Workers join automatically via
            authenticated registration and capability attestation.
          </p>
        )}
      </div>
    </dialog>
  );
}
