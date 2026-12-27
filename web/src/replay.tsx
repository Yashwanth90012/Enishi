import { useEffect, useState } from "react";
import {
  Play,
  Pause,
  SkipBack,
  SkipForward,
  ChevronsLeft,
  ChevronsRight,
  ShieldCheck,
  Upload,
  Lock,
} from "lucide-react";
import { Avatar, Instrument, Knot } from "./art";
import { computeLayout, describe, displayName, isThreat, score } from "./graph";
import { Data, EventRow } from "./runtime";

type FoldedState = {
  agents: Record<string, Data>;
  online: Record<string, boolean>;
  excluded: Set<string>;
  waitingFor: string | null;
  edges: {
    key: string;
    from: string;
    to: string;
    threat: boolean;
    active: boolean;
  }[];
  activeEvent: EventRow | null;
};

function foldReceiptState(receipt: Data, cursor: number): FoldedState {
  const agents: Record<string, Data> = JSON.parse(
    JSON.stringify(receipt.summary?.initial || {}),
  );
  const online: Record<string, boolean> = {};
  Object.entries<Data>(agents).forEach(([id, a]) => {
    online[id] = !!a?.profile?.available;
  });
  const excluded = new Set<string>();
  let waitingFor: string | null = null;
  const edges: FoldedState["edges"] = [];
  const events: EventRow[] = receipt.events || [];
  const upto = Math.max(0, Math.min(cursor, events.length - 1));

  for (let i = 0; i <= upto; i++) {
    const e = events[i];
    const d = e.detail || {};
    switch (e.kind) {
      case "registration": {
        const p = d.profile;
        if (p?.id && !agents[p.id]) {
          agents[p.id] = {
            profile: p,
            enabled: true,
            reputation: { successes: 0, failures: 0, score: 50 },
            capability_reputation: {},
          };
          online[p.id] = false;
        }
        break;
      }
      case "attestation": {
        if (d.role && agents[d.role] && Array.isArray(d.verified_capabilities)) {
          agents[d.role].profile.verified_capabilities =
            d.verified_capabilities;
        }
        break;
      }
      case "ONLINE":
        if (d.role) online[d.role] = true;
        break;
      case "OFFLINE":
      case "FAILED":
        if (d.role) online[d.role] = false;
        break;
      case "waiting_for_capability":
        waitingFor = d.missing_capability || "unknown";
        break;
      case "vacancy_resolved":
        waitingFor = null;
        break;
      case "recovery":
        if (d.excluded) excluded.add(d.excluded);
        break;
      case "verification":
        if (d.agent && agents[d.agent] && d.after) {
          agents[d.agent].reputation = d.after;
        }
        break;
      case "network": {
        const from = d.actor;
        const to = d.message?.header?.recipient;
        if (from && to) {
          edges.push({
            key: e.hash,
            from,
            to,
            threat: isThreat(e),
            active: i === upto,
          });
        }
        break;
      }
      case "terminal":
        waitingFor = null;
        break;
      default:
        break;
    }
  }
  return {
    agents,
    online,
    excluded,
    waitingFor,
    edges: edges.map((ed, idx, arr) => ({ ...ed, active: idx === arr.length - 1 && events[upto]?.hash === ed.key })),
    activeEvent: events[upto] || null,
  };
}

export function TrustReplay({
  initialRaw,
  initialPin,
}: {
  initialRaw?: string;
  initialPin?: string;
}) {
  const [rawJson, setRawJson] = useState(initialRaw || "");
  const [trustedPin, setTrustedPin] = useState(initialPin || "");
  const [verifyState, setVerifyState] = useState<{
    status: "idle" | "checking" | "ok" | "err";
    message?: string;
    data?: Data;
  }>({ status: "idle" });
  const [cursor, setCursor] = useState(0);
  const [playing, setPlaying] = useState(false);
  const [speed, setSpeed] = useState(1);

  async function verifyAndLoad(raw: string, pin: string) {
    setPlaying(false);
    setVerifyState({ status: "checking" });
    try {
      const res = await fetch("/receipt/verify", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ receipt_json: raw, trusted_pin: pin }),
        signal: AbortSignal.timeout(10000),
      });
      const body = await res.json().catch(() => ({
        verified: false,
        error: "Server returned invalid JSON or payload too large.",
      }));
      if (!res.ok || !body.verified) {
        setVerifyState({
          status: "err",
          message: body.error || `Rejected (HTTP ${res.status})`,
        });
        return;
      }
      setCursor(0);
      setVerifyState({ status: "ok", data: body });
    } catch (e) {
      setVerifyState({ status: "err", message: String(e) });
    }
  }

  useEffect(() => {
    if (initialRaw && initialPin) {
      setRawJson(initialRaw);
      setTrustedPin(initialPin);
      void verifyAndLoad(initialRaw, initialPin);
    } else {
      setVerifyState({ status: "idle" });
      setPlaying(false);
    }
  }, [initialRaw, initialPin]);

  const events: EventRow[] = verifyState.data?.receipt?.events || [];

  useEffect(() => {
    if (!playing || !events.length) return;
    if (cursor >= events.length - 1) {
      setPlaying(false);
      return;
    }
    const timer = window.setTimeout(
      () => setCursor((c) => Math.min(events.length - 1, c + 1)),
      Math.round(900 / speed),
    );
    return () => clearTimeout(timer);
  }, [playing, cursor, events.length, speed]);

  const folded =
    verifyState.status === "ok" && verifyState.data?.receipt
      ? foldReceiptState(verifyState.data.receipt, cursor)
      : null;

  const ids = folded ? Object.keys(folded.agents).sort() : [];
  const pos = computeLayout(ids);

  const onFile = async (file: File | undefined, target: "json" | "pin") => {
    if (!file) return;
    const text = await file.text();
    if (target === "json") setRawJson(text);
    else setTrustedPin(text.trim());
  };

  return (
    <section className="glass panel replayBox">
      <div className="row">
        <h3>
          <ShieldCheck />
          Trust Replay · AI Agent Flight Recorder
        </h3>
        <span className="pill muted">
          Read-only · No agents rerun · No LLM calls
        </span>
      </div>
      <small>
        Verifies the Ed25519 + ML-DSA-65 signature and full hash chain against a{" "}
        <b>separately trusted issuer public pin</b> before unlocking playback.
      </small>

      <details className="replayImport" open={verifyState.status !== "ok"}>
        <summary>
          <Upload /> Import or tamper-test receipt JSON + trusted pin
        </summary>
        <div className="replayForm">
          <label>
            Exported Trust Receipt (.json)
            <input
              type="file"
              accept=".json,application/json"
              onChange={(e) => void onFile(e.target.files?.[0], "json")}
            />
            <textarea
              aria-label="Receipt JSON for replay"
              rows={3}
              value={rawJson}
              onChange={(e) => setRawJson(e.target.value)}
              placeholder='Paste exported receipt JSON…'
            />
          </label>
          <label>
            Separately trusted issuer public pin (.pub)
            <input
              type="file"
              accept=".pub,.txt,text/plain"
              onChange={(e) => void onFile(e.target.files?.[0], "pin")}
            />
            <textarea
              aria-label="Trusted issuer public pin"
              rows={2}
              value={trustedPin}
              onChange={(e) => setTrustedPin(e.target.value)}
              placeholder="Paste independently trusted hybrid public pin…"
            />
          </label>
          <button
            className="primary"
            disabled={verifyState.status === "checking"}
            onClick={() => void verifyAndLoad(rawJson, trustedPin)}
          >
            <ShieldCheck />
            {verifyState.status === "checking"
              ? "Verifying hybrid proof…"
              : "Verify & load replay"}
          </button>
        </div>
      </details>

      {verifyState.status === "err" && (
        <div className="composerMeta rejected replayLock" role="alert">
          <Lock /> <b>Replay locked:</b> {verifyState.message}
        </div>
      )}

      {verifyState.status === "ok" && folded && (
        <div className="replayActive">
          <div className="composerMeta" role="status">
            <b>
              Verified · {verifyState.data!.policy} · {events.length} signed
              events
            </b>
            <br />
            <small>{verifyState.data!.signed_scope?.note}</small>
          </div>

          <div className="replayControls">
            <button
              className="icon"
              aria-label="Jump to start"
              onClick={() => {
                setPlaying(false);
                setCursor(0);
              }}
            >
              <ChevronsLeft />
            </button>
            <button
              className="icon"
              aria-label="Previous event"
              disabled={cursor === 0}
              onClick={() => {
                setPlaying(false);
                setCursor((c) => Math.max(0, c - 1));
              }}
            >
              <SkipBack />
            </button>
            <button
              className="secondaryBtn"
              aria-label={playing ? "Pause replay" : "Play replay"}
              onClick={() => {
                if (cursor >= events.length - 1) setCursor(0);
                setPlaying((p) => !p);
              }}
            >
              {playing ? <Pause /> : <Play />}
              {playing ? "Pause" : "Play"}
            </button>
            <button
              className="icon"
              aria-label="Next event"
              disabled={cursor >= events.length - 1}
              onClick={() => {
                setPlaying(false);
                setCursor((c) => Math.min(events.length - 1, c + 1));
              }}
            >
              <SkipForward />
            </button>
            <button
              className="icon"
              aria-label="Jump to end"
              onClick={() => {
                setPlaying(false);
                setCursor(events.length - 1);
              }}
            >
              <ChevronsRight />
            </button>
            <input
              type="range"
              aria-label="Replay timeline scrubber"
              min={0}
              max={Math.max(0, events.length - 1)}
              value={cursor}
              onChange={(e) => {
                setPlaying(false);
                setCursor(Number(e.target.value));
              }}
            />
            <span className="pill muted">
              {cursor + 1} / {events.length}
            </span>
            <select
              aria-label="Replay speed"
              value={speed}
              onChange={(e) => setSpeed(Number(e.target.value))}
            >
              <option value={0.5}>0.5×</option>
              <option value={1}>1×</option>
              <option value={2}>2×</option>
            </select>
          </div>

          <div className="replayGrid">
            <div className="replayStage">
              {folded.waitingFor && (
                <div className="replayWaitBadge">
                  WAITING_FOR_CAPABILITY: <b>{folded.waitingFor}</b>
                </div>
              )}
              <Instrument />
              <div className="hub">
                <Knot />
              </div>
              <svg
                className="edges"
                viewBox="0 0 100 100"
                preserveAspectRatio="none"
                aria-hidden
              >
                {folded.edges.map((ed) => {
                  const a = pos[ed.from];
                  const b = pos[ed.to];
                  if (!a || !b) return null;
                  const path = `M${a[0]} ${a[1]} Q${(a[0] + b[0]) / 2 + 4} ${(a[1] + b[1]) / 2 - 5} ${b[0]} ${b[1]}`;
                  return (
                    <path
                      key={ed.key}
                      d={path}
                      fill="none"
                      vectorEffect="non-scaling-stroke"
                      strokeWidth={ed.active ? "2.4" : "1.1"}
                      stroke={ed.threat ? "#b83f31" : "#1f7a61"}
                      opacity={ed.active ? 0.95 : 0.25}
                    />
                  );
                })}
              </svg>
              {ids.map((id) => {
                const pt = pos[id];
                const ag = folded.agents[id];
                const bad = folded.excluded.has(id);
                const on = folded.online[id];
                return (
                  <div
                    key={id}
                    className={
                      "node " +
                      (on ? "ONLINE" : "OFFLINE") +
                      (bad ? " threat" : "")
                    }
                    style={{ left: pt[0] + "%", top: pt[1] + "%" }}
                  >
                    <span className="nodeBody">
                      <Avatar role={id} threat={bad} />
                      <i />
                    </span>
                    <span className="tag">
                      {displayName(id, folded.agents)}
                      {ag?.reputation && <b>{score(ag.reputation.score)}</b>}
                    </span>
                  </div>
                );
              })}
            </div>

            {folded.activeEvent && (
              <div className="replayInspector">
                <div className="row">
                  <b>
                    #{String(folded.activeEvent.index + 1).padStart(3, "0")} ·{" "}
                    {folded.activeEvent.kind}
                  </b>
                  <span
                    className={
                      "pill " + (isThreat(folded.activeEvent) ? "no" : "ok")
                    }
                  >
                    {isThreat(folded.activeEvent) ? "incident" : "recorded"}
                  </span>
                </div>
                <p>{describe(folded.activeEvent)}</p>
                <small>Hash link</small>
                <code>
                  {folded.activeEvent.previous.slice(0, 14)}… →{" "}
                  {folded.activeEvent.hash.slice(0, 14)}…
                </code>
                <pre>{JSON.stringify(folded.activeEvent.detail, null, 2)}</pre>
              </div>
            )}
          </div>
        </div>
      )}
    </section>
  );
}
