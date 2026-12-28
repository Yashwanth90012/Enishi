import { useState } from "react";
import { GitBranch, Scale, Users } from "lucide-react";
import { Data, EventRow, Live } from "./runtime";
import { score } from "./graph";

function SlotList({ slots }: { slots: Data[] }) {
  return (
    <div className="teamSlots">
      {slots.map((s) => (
        <div className="teamSlot" key={s.task + "-" + s.agent_id}>
          <div>
            <b>
              <code>{s.task}</code> → {s.agent_name}
            </b>
            <small>
              Owner: {s.owner} · Cap trust: <b>{score(s.capability_score)}</b> (
              {s.capability_samples} sample
              {s.capability_samples === 1 ? "" : "s"}) · Global:{" "}
              {score(s.global_score)} ({s.global_samples})
            </small>
            {s.backup_ids?.length > 0 ? (
              <small className="jade">Backup: {s.backup_ids.join(", ")}</small>
            ) : (
              <small className="portalWarn">No spare attested backup</small>
            )}
          </div>
          <span className="pill ok">primary</span>
        </div>
      ))}
    </div>
  );
}

export function TeamComposerPanel({
  events,
  live,
  domain,
  fixture,
}: {
  events: EventRow[];
  live: Live;
  domain: string;
  fixture: string;
}) {
  const [comparison, setComparison] = useState<Data | null>(null);
  const [loading, setLoading] = useState(false);

  const planEv = events.findLast((e) => e.kind === "team_plan");
  const compEv = events.findLast(
    (e) => e.kind === "team_composed" || e.kind === "team_recomposed",
  );
  const report = compEv?.detail?.report;
  const graph: Data[] =
    planEv?.detail?.dependency_graph || comparison?.dependency_graph || [];

  const runCompare = async () => {
    setLoading(true);
    try {
      const res = await live.cmd({
        op: "compare_team",
        domain,
        case: fixture,
      });
      setComparison(res);
    } catch {
      setComparison(null);
    } finally {
      setLoading(false);
    }
  };

  if (!report && !comparison && !planEv) {
    return (
      <section className="glass discovery teamPanel">
        <div className="row">
          <h3>
            <Users />
            Team composer &amp; capability trust
          </h3>
          <button
            className="secondaryBtn"
            disabled={loading || live.disconnected}
            onClick={() => void runCompare()}
          >
            <Scale />
            {loading ? "Comparing…" : "Preview team & benchmark"}
          </button>
        </div>
        <small>
          Ranks bounded candidate teams using capability-specific verified
          reputation (neutral prior 50.0 with sample counts), availability,
          workload, ownership diversity, and backup coverage.
        </small>
      </section>
    );
  }

  const activeReport = report || comparison?.live;
  const bench = comparison?.benchmark;

  return (
    <section className="glass discovery teamPanel">
      <div className="row">
        <h3>
          <Users />
          Team composer
          {compEv?.kind === "team_recomposed" && (
            <span className="pill warn">
              recomposed ({compEv.detail.stage})
            </span>
          )}
        </h3>
        <button
          className="secondaryBtn"
          disabled={loading || live.disconnected}
          onClick={() => void runCompare()}
        >
          <Scale />
          {loading ? "Comparing…" : "Compare vs global baseline"}
        </button>
      </div>

      {graph.length > 0 && (
        <div className="depGraph">
          <GitBranch />
          {graph.map((node, i) => (
            <span key={node.id} className="depStep">
              {i > 0 && <span className="depArrow">→</span>}
              <code className="pill muted">
                {node.capability}
                {node.depends_on?.length > 0
                  ? ` (after ${node.depends_on.join(", ")})`
                  : " (root)"}
              </code>
            </span>
          ))}
        </div>
      )}

      {activeReport && (
        <>
          <small className="teamWeights">
            Weights ·{" "}
            {Object.entries<number>(activeReport.weights)
              .map(
                ([name, w]) =>
                  name.replaceAll("_", " ") + " " + (100 * w).toFixed(0) + "%",
              )
              .join(" · ")}{" "}
            {activeReport.disclaimer}
          </small>

          {activeReport.selected ? (
            <div className="discBlock">
              <div className="row discHead">
                <b>
                  Selected team · Score{" "}
                  {score(activeReport.selected.breakdown.total)}
                </b>
                <small>
                  Cap trust {activeReport.selected.breakdown.cap_trust} · Load{" "}
                  {activeReport.selected.breakdown.workload} · Diversity{" "}
                  {activeReport.selected.breakdown.ownership_diversity} · Backup{" "}
                  {activeReport.selected.breakdown.backup_coverage}
                </small>
              </div>
              <SlotList slots={activeReport.selected.assignments} />
              <div className="teamReasons">
                {(activeReport.selected.reasons || []).map((r: string) => (
                  <small key={r}>· {r}</small>
                ))}
              </div>
            </div>
          ) : (
            <div className="composerMeta rejected">
              <b>Incomplete team:</b> Missing eligible verified partner for{" "}
              <code>{activeReport.missing_capability}</code>.
            </div>
          )}

          {activeReport.shortlisted?.length > 1 && (
            <details className="techProof">
              <summary>
                Shortlisted teams ({activeReport.shortlisted.length})
              </summary>
              <div className="discGrid">
                {activeReport.shortlisted.map((t: Data, i: number) => (
                  <div
                    key={t.team_key}
                    className={"discRow " + (i === 0 ? "chosen" : "")}
                  >
                    <div>
                      <b>
                        #{i + 1} · {t.team_key}
                      </b>
                      <small>
                        Owners: {t.distinct_owners} · Samples:{" "}
                        {t.total_capability_samples} · Cap trust:{" "}
                        {t.breakdown.cap_trust}
                      </small>
                    </div>
                    <span className="discScore">
                      {score(t.breakdown.total)}
                    </span>
                  </div>
                ))}
              </div>
            </details>
          )}

          {activeReport.rejected?.length > 0 && (
            <details className="techProof">
              <summary>
                Hard-filtered / rejected candidates (
                {activeReport.rejected.length})
              </summary>
              <div className="discGrid">
                {activeReport.rejected.map((r: Data, idx: number) => (
                  <div className="discRow rejected" key={r.task + r.id + idx}>
                    <div>
                      <b>
                        {r.name} · <code>{r.task}</code>
                      </b>
                      <small>
                        Cap: {score(r.capability_score)} ({r.capability_samples}{" "}
                        samples) · Global: {score(r.global_score)}
                      </small>
                    </div>
                    <span className="pill no">{r.reason}</span>
                  </div>
                ))}
              </div>
            </details>
          )}

          {activeReport.baseline_global && (
            <details className="techProof">
              <summary>
                Baseline highest-global-reputation comparison (score{" "}
                {score(activeReport.baseline_global.team_score_under_composer)})
              </summary>
              <small>{activeReport.baseline_global.rule}</small>
              <SlotList slots={activeReport.baseline_global.assignments} />
            </details>
          )}
        </>
      )}

      {bench && (
        <div className="benchBox">
          <div className="row">
            <b>{bench.label}</b>
            <span className="pill muted">synthetic</span>
          </div>
          <small>{bench.trade_off}</small>
          <div className="diffBox">
            <div>
              <span>Team Composer selected</span>
              <code>
                {bench.report.selected.team_key} (score{" "}
                {score(bench.report.selected.breakdown.total)})
              </code>
            </div>
            <div>
              <span>Highest-global-reputation baseline</span>
              <code>
                {bench.report.baseline_global.assignments
                  .map((a: Data) => `${a.task}=${a.agent_id}`)
                  .join(",")}{" "}
                (score{" "}
                {score(bench.report.baseline_global.team_score_under_composer)})
              </code>
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
