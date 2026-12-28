import { useEffect, useState, useRef } from "react";
import {
  Activity,
  ChevronDown,
  Expand,
  Shrink,
  ShieldCheck,
  X,
  ScanLine,
  ZoomIn,
  ZoomOut,
  RotateCcw,
  Trophy,
} from "lucide-react";
import { Avatar, Instrument, Knot } from "./art";
import { Live, EventRow, Data } from "./runtime";

export const score = (n: number) => Number(n.toFixed(2));

export function displayName(
  role: string,
  agents?: Record<string, Data>,
): string {
  return agents?.[role]?.profile?.name || role;
}

// Compute balanced orbital geometry purely from the live list of enrolled IDs — zero fixed role-to-ID map.
export function computeLayout(ids: string[]): Record<string, [number, number]> {
  const sorted = [...ids].sort();
  const pos: Record<string, [number, number]> = { network: [50, 50] };
  const n = sorted.length;
  if (n === 0) return pos;
  const ring = (items: string[], rx: number, ry: number, phase: number) => {
    items.forEach((id, i) => {
      const a = phase + (i * 2 * Math.PI) / Math.max(items.length, 1);
      pos[id] = [50 + Math.cos(a) * rx, 50 + Math.sin(a) * ry];
    });
  };
  if (n <= 12) {
    const rx = n <= 7 ? 35 : 39;
    const ry = n <= 7 ? 32 : 34;
    ring(sorted, rx, ry, -Math.PI / 2);
  } else {
    const inner = sorted.slice(0, 6);
    const outer = sorted.slice(6);
    ring(inner, 25, 23, -Math.PI / 2);
    ring(outer, 41, 36, -Math.PI / 2 + Math.PI / Math.max(outer.length, 1));
  }
  return pos;
}

export function describe({ kind, detail: d }: EventRow) {
  const who = d.profile?.name || d.role || d.actor || d.agent || "Worker";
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
    case "command_rejected":
      return "Command rejected · " + d.reason;
    case "team_plan":
      return "Team dependency plan constructed";
    case "team_composed":
      return (
        "Team composed · " +
        (d.report?.selected?.team_key ||
          "incomplete (" + d.report?.missing_capability + ")")
      );
    case "team_recomposed":
      return (
        "Team recomposed (" +
        d.stage +
        ") · " +
        (d.report?.selected?.team_key || "waiting")
      );
    case "waiting_for_capability":
      return "Waiting for capability · " + d.missing_capability;
    case "vacancy_resolved":
      return "Vacancy resolved · " + d.capability + " → " + d.recruited;
    case "network":
      return (
        who +
        " · " +
        d.message.header.action +
        " · " +
        d.response +
        (d.response !== "accepted" &&
        d.before?.score != null &&
        d.after?.score != null
          ? " · " +
            d.target +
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
      return "TrustGuard excluded " + d.excluded;
    case "discovery":
      return "Discovery · " + (d.selected || "No eligible worker");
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
    case "ai_fallback":
      return who + " · Fallback to offline · " + d.reason;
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
        <p className="empty">Waiting for the first agent to enroll.</p>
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

export function isThreat(e: EventRow) {
  return (
    (e.kind === "network" && e.detail.response !== "accepted") ||
    (e.kind === "verification" && !e.detail.accepted) ||
    e.kind === "ai_error" ||
    (e.kind === "ai_call" && !e.detail.verified) ||
    e.kind === "command_rejected"
  );
}

export function AiTrace({ events }: { events: EventRow[] }) {
  const rows = events.filter(
    (e) =>
      e.kind === "ai_call" ||
      e.kind === "ai_error" ||
      e.kind === "ai_fallback",
  );
  if (!rows.length) return null;
  return (
    <section className="glass discovery aiTrace">
      <div className="row">
        <h3>
          <Activity />
          AI collaboration trace
        </h3>
        <small>
          {rows.filter((r) => r.kind === "ai_call").length} model calls
        </small>
      </div>
      <div className="discGrid aiList">
        {rows.map((e) => {
          const d = e.detail;
          const isErr = e.kind === "ai_error";
          const isFb = e.kind === "ai_fallback";
          return (
            <div
              key={e.hash}
              className={
                "discRow aiRow " +
                (isErr || isFb || !d.verified ? "rejected" : "chosen")
              }
            >
              <div>
                <b>
                  {d.actor} · {d.stage}
                </b>
                <small>
                  {d.provider || "Planner"}{d.model ? " · " + d.model : ""}
                  {!isErr && !isFb && (
                    <>
                      {" "}
                      · {d.latency_ms} ms · {d.prompt_tokens}→
                      {d.completion_tokens} tok
                    </>
                  )}
                </small>
                <p className="aiSummary">
                  {isFb
                    ? "Automatic fallback to deterministic offline planner: " +
                      d.reason
                    : isErr
                      ? d.reason
                      : d.verified_summary || d.summary}
                </p>
                {!isErr && !isFb && d.model_explanation && (
                  <small className="unverifiedNote">
                    <b>Unverified model note:</b> {d.model_explanation}
                  </small>
                )}
                {!isErr && !isFb && d.prose_warning && (
                  <small className="proseWarn">{d.prose_warning}</small>
                )}
              </div>
              <div className="discRight">
                <span
                  className={
                    "pill " +
                    (isFb ? "warn" : isErr || !d.verified ? "no" : "ok")
                  }
                >
                  {isFb
                    ? "fallback"
                    : isErr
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

export function DiscoveryFeed({ events }: { events: EventRow[] }) {
  const rows = events
    .filter((e) => e.kind === "discovery")
    .slice(-3)
    .reverse();
  if (!rows.length) return null;
  return (
    <section className="glass discovery">
      <div className="row">
        <h3>
          <ScanLine />
          Autonomous discovery
        </h3>
        <small>
          {rows.length} recent decision{rows.length === 1 ? "" : "s"}
        </small>
      </div>
      {rows.map((e) => {
        const d = e.detail;
        return (
          <div className="discBlock" key={e.hash}>
            <div className="row discHead">
              <b>
                Task: <code>{d.task}</code> →{" "}
                <span className={d.selected ? "jade" : "alert"}>
                  {d.selected ? d.selected : "No eligible partner"}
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
                      <b>{c.name || c.id}</b>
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

export function Leaderboard({
  live,
  inspect,
}: {
  live: Live;
  inspect: (r: string) => void;
}) {
  const agents = live.status?.agents || {};
  const workers = live.status?.workers || {};
  const rows = Object.entries<Data>(agents)
    .map(([id, a]) => ({
      id,
      name: displayName(id, agents),
      score: score(a.reputation.score),
      ok: a.reputation.successes,
      fail: a.reputation.failures,
      attested: a.profile.verified_capabilities?.length || 0,
      claimed: a.profile.capabilities?.length || 0,
      state: workers[id]?.state || "OFFLINE",
    }))
    .sort((a, b) => b.score - a.score || a.id.localeCompare(b.id));
  if (!rows.length) return null;
  return (
    <section className="glass leaderboard">
      <div className="row">
        <h3>
          <Trophy />
          Live trust standings
        </h3>
        <small>{rows.length} ranked from ledger</small>
      </div>
      <table>
        <thead>
          <tr>
            <th>Agent</th>
            <th>State</th>
            <th>Caps</th>
            <th className="num">Verified / Failed</th>
            <th className="num">Score</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((r) => (
            <tr key={r.id}>
              <td>
                <button className="link" onClick={() => inspect(r.id)}>
                  {r.name}
                </button>
              </td>
              <td>
                <span
                  className={"pill " + (r.state === "ONLINE" ? "ok" : "muted")}
                >
                  {r.state.toLowerCase()}
                </span>
              </td>
              <td>
                {r.attested}/{r.claimed}
              </td>
              <td className="num">
                {r.ok} / {r.fail}
              </td>
              <td className="num">
                <b>{r.score}</b>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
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
  const [filter, setFilter] = useState<
    "all" | "online" | "attested" | "threats" | "mission"
  >("all");
  const [zoom, setZoom] = useState(1);
  const [pan, setPan] = useState<[number, number]>([0, 0]);
  const dragging = useRef<{
    x: number;
    y: number;
    px: number;
    py: number;
  } | null>(null);

  const { events, status } = live;
  const workers = status!.workers;
  const agents = status!.agents;
  const connected = Object.values<Data>(workers).filter(
    (w) => w.state === "ONLINE",
  ).length;
  const lastStart = events.findLastIndex((e) => e.kind === "started");
  const recent = lastStart >= 0 ? events.slice(lastStart) : [];
  const traffic = recent.filter((e) => e.kind === "network");

  const attackers = events
    .filter((e) => e.kind === "network" && isThreat(e))
    .map((e) => e.detail.actor);
  const missionParticipants = new Set<string>();
  recent.forEach((e) => {
    if (e.kind === "assignment" && e.detail.actor)
      missionParticipants.add(e.detail.actor);
    if (e.kind === "network") {
      if (e.detail.actor) missionParticipants.add(e.detail.actor);
      if (e.detail.message?.header?.recipient)
        missionParticipants.add(e.detail.message.header.recipient);
    }
  });

  // Render strictly from actually enrolled / enrolling / observed agent IDs — no static role list.
  const roleSet = new Set<string>();
  Object.keys(agents).forEach((id) => roleSet.add(id));
  Object.entries<Data>(workers).forEach(([id, w]) => {
    if (w.state === "ONLINE" || w.state === "ENROLLING" || w.open)
      roleSet.add(id);
  });
  attackers.forEach((id) => {
    if (workers[id]) roleSet.add(id);
  });
  const roles = [...roleSet].sort();
  const crowded = roles.length >= 8;
  const pos = computeLayout(roles);

  const matchesFilter = (role: string) => {
    const w = workers[role];
    const ag = agents[role];
    if (filter === "online") return w?.state === "ONLINE";
    if (filter === "attested")
      return (ag?.profile?.verified_capabilities?.length || 0) > 0;
    if (filter === "threats") return attackers.includes(role);
    if (filter === "mission")
      return missionParticipants.size === 0 || missionParticipants.has(role);
    return true;
  };

  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (e.key === "Escape") expand(false);
    }
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, []);

  return (
    <section
      className={
        "plot glass " + (wide ? "wide " : "") + (crowded ? "crowded" : "")
      }
    >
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
      <div className="graphControls" aria-label="Graph filters and zoom">
        {(["all", "online", "attested", "threats", "mission"] as const).map(
          (f) => (
            <button
              key={f}
              aria-pressed={filter === f}
              onClick={() => setFilter(f)}
            >
              {f === "mission"
                ? "Focus mission"
                : f[0].toUpperCase() + f.slice(1)}
            </button>
          ),
        )}
        <span className="zoomTools">
          <button
            aria-label="Zoom out"
            onClick={() =>
              setZoom((z) => Math.max(0.7, Number((z - 0.15).toFixed(2))))
            }
          >
            <ZoomOut />
          </button>
          <button
            aria-label="Zoom in"
            onClick={() =>
              setZoom((z) => Math.min(1.6, Number((z + 0.15).toFixed(2))))
            }
          >
            <ZoomIn />
          </button>
          <button
            aria-label="Reset view"
            onClick={() => {
              setZoom(1);
              setPan([0, 0]);
            }}
          >
            <RotateCcw />
          </button>
        </span>
      </div>
      <div
        className="field"
        onWheel={(e) => {
          if (!e.ctrlKey) return;
          e.preventDefault();
          setZoom((z) =>
            Math.max(
              0.7,
              Math.min(
                1.6,
                Number((z + (e.deltaY < 0 ? 0.1 : -0.1)).toFixed(2)),
              ),
            ),
          );
        }}
        onPointerDown={(e) => {
          if ((e.target as HTMLElement).closest("button")) return;
          dragging.current = {
            x: e.clientX,
            y: e.clientY,
            px: pan[0],
            py: pan[1],
          };
        }}
        onPointerMove={(e) => {
          if (!dragging.current) return;
          setPan([
            dragging.current.px + (e.clientX - dragging.current.x),
            dragging.current.py + (e.clientY - dragging.current.y),
          ]);
        }}
        onPointerUp={() => {
          dragging.current = null;
        }}
        onPointerLeave={() => {
          dragging.current = null;
        }}
      >
        <div
          className="canvasTransform"
          style={{
            transform: `translate(${pan[0]}px, ${pan[1]}px) scale(${zoom})`,
          }}
        >
          <Instrument />
          <div className="hub" title="ENISHI coordinator hub">
            <Knot />
          </div>
          <svg
            className="edges"
            viewBox="0 0 100 100"
            preserveAspectRatio="none"
            aria-hidden
          >
            {traffic.map((e) => {
              const a = pos[e.detail.actor];
              const b = pos[e.detail.message.header.recipient];
              if (!a || !b) return null;
              const path =
                "M" +
                a.join(" ") +
                " Q" +
                ((a[0] + b[0]) / 2 + 4) +
                " " +
                ((a[1] + b[1]) / 2 - 5) +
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
                    strokeWidth=".6"
                    strokeLinecap="round"
                    pathLength="100"
                  />
                </g>
              );
            })}
          </svg>
          {roles.map((role) => {
            const state = workers[role]?.state || "OFFLINE";
            const agent = agents[role];
            const danger = attackers.includes(role);
            const label = displayName(role, agents);
            const pt = pos[role];
            const dim = !matchesFilter(role);
            return (
              <button
                key={role}
                style={{ left: pt[0] + "%", top: pt[1] + "%" }}
                className={
                  "node " +
                  state +
                  (danger ? " threat" : "") +
                  (danger ? " enemy" : "") +
                  (workers[role]?.open ? " openAgent" : "") +
                  (dim ? " dimmed" : "")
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
      </div>
      <div className="legend">
        <span>
          <i />
          {connected} online
        </span>
        <span>
          <i className="idle" />
          Enrolling / Offline
        </span>
        <span>
          <i className="wire" />
          Signed message
        </span>
      </div>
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
  const danger = live.events.some(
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
              {w?.paused
                ? "PAUSED (retained)"
                : w?.state === "OFFLINE" && w?.registered
                  ? "OFFLINE (retained)"
                  : w?.state || "OFFLINE"}
              {p && " · " + p.owner}
            </small>
          </div>
          <span
            className={
              "pill " +
              (w?.state === "ONLINE"
                ? "ok"
                : w?.paused
                  ? "warn"
                  : "muted")
            }
          >
            {w?.paused
              ? "PAUSED"
              : w?.state || "OFFLINE"}
          </span>
        </div>
        {m ? (
          <>
            {w?.state !== "ONLINE" && (
              <p>
                <small>
                  Agent record retained in this sandbox (not deleted)
                  {w?.offline_reason ? " · " + w.offline_reason : ""}.
                </small>
              </p>
            )}
            <div className="pairs">
              {[
                ["Key-bound ID", p.id],
                [m.claims ? "Declared test owner" : "Owner", p.owner],
                ["Trust score", score(m.reputation.score)],
                ["Permissions", p.permissions.join(", ") || "None"],
                [
                  "Last heartbeat",
                  w?.last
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
            {m.claims && (
              <div>
                <p>{m.claims.description}</p>
                <p>Declared tools · {m.claims.tools.join(", ") || "None"}</p>
                <p>
                  Requested permissions ·{" "}
                  {m.claims.requested_permissions?.join(", ") ??
                    "Server defaults"}
                </p>
                {m.claims.manifests.map((c: Data) => (
                  <p key={c.name}>
                    {c.name} · {c.description}
                  </p>
                ))}
              </div>
            )}
            <button
              className="secondaryBtn"
              disabled={
                !!live.busy ||
                live.disconnected ||
                live.status!.current?.state === "running"
              }
              onClick={() =>
                live.act("switch", () =>
                  live.cmd({ op: "switch", role, on: !m.enabled }),
                )
              }
            >
              {m.enabled ? "Pause participation" : "Resume participation"}
            </button>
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
            {m.capability_reputation &&
              Object.keys(m.capability_reputation).length > 0 && (
                <>
                  <h3>Capability reputation</h3>
                  <div className="pairs">
                    {Object.entries<Data>(m.capability_reputation).map(
                      ([cap, st]) => (
                        <div className="row" key={cap}>
                          <span>{cap}</span>
                          <b>
                            {score(st.score)} ({st.successes}✓ / {st.failures}✗)
                          </b>
                        </div>
                      ),
                    )}
                  </div>
                </>
              )}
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
