import { useState, useEffect, useRef } from "react";
export type Data = Record<string, any>;
export type EventRow = {
  arrived?: number;
  index: number;
  hash: string;
  previous: string;
  kind: string;
  detail: Data;
};
type Session = {
  session: string;
  authority: string;
  resumed?: boolean;
  idle_timeout_secs?: number;
};

async function post(path: string, body: Data, raw = false) {
  const res = await fetch("/live" + path, {
    method: "POST",
    credentials: "same-origin",
    headers: {
      "Content-Type": "application/json",
    },
    body: JSON.stringify(body),
    signal: AbortSignal.timeout(8500),
  });
  if (!res.ok) {
    const e = await res.json().catch(() => ({}));
    const err = new Error(e.error || "Request failed (" + res.status + ")");
    (err as any).status = res.status;
    throw err;
  }
  return raw ? res.text() : res.json();
}

async function closeServerSession(s: Session) {
  try {
    await fetch("/live/" + s.session + "/control", {
      method: "POST",
      credentials: "same-origin",
      headers: {
        "Content-Type": "application/json",
      },
      body: '{"op":"close"}',
      keepalive: true,
    });
  } catch {
    // Ignore close errors during cleanup
  }
}

export function useLive() {
  const ref = useRef<Session | null>(null);
  const explicitNewRef = useRef(false);
  const [status, setStatus] = useState<Data>(),
    [catalog, setCatalog] = useState<Data>(),
    [events, setEvents] = useState<EventRow[]>([]),
    [error, setError] = useState(""),
    [disconnected, setDisconnected] = useState(false),
    [resumed, setResumed] = useState(false),
    [sessionEnded, setSessionEnded] = useState(false),
    [busy, setBusy] = useState(""),
    [epoch, restart] = useState(0);

  const cmd = (request: Data, raw = false) => {
    const s = ref.current;
    if (!s) throw new Error("Open a new sandbox to reconnect.");
    return post("/" + s.session + "/control", request, raw);
  };

  useEffect(() => {
    if (sessionEnded) return;
    let ended = false,
      timer = 0,
      from = 0;
    setStatus(undefined);
    setCatalog(undefined);
    setError("");
    setEvents([]);
    setDisconnected(false);
    setResumed(false);

    async function poll() {
      try {
        const response = await cmd({ op: "status" });
        const rows =
          response.cursor > from ? await cmd({ op: "events", from }) : null;
        if (ended) return;
        setDisconnected(false);
        setStatus(response);
        if (rows) {
          setEvents((old) => [
            ...old,
            ...rows.events.map((row: EventRow) => ({
              ...row,
              arrived: performance.now(),
            })),
          ]);
          from = rows.next;
        }
      } catch (e: any) {
        if (!ended) {
          setDisconnected(true);
          setError(
            e?.status === 403
              ? "Session expired or ended. Open a new sandbox to continue."
              : String(e),
          );
          if (e?.status === 403) {
            ended = true;
            clearTimeout(timer);
            return;
          }
        }
      }
      if (!ended) timer = window.setTimeout(poll, 500);
    }

    async function init() {
      try {
        let s: Session | null = null;
        const replaceExisting = explicitNewRef.current;
        explicitNewRef.current = false;
        if (!replaceExisting) {
          try {
            const resumedResp = await post("/resume", {});
            s = {
              session: resumedResp.session,
              authority: resumedResp.authority,
              resumed: true,
              idle_timeout_secs: resumedResp.idle_timeout_secs,
            };
          } catch (e: any) {
            if (e?.status !== 401 && e?.status !== 403 && e?.status !== 404) {
              throw e;
            }
          }
        }
        if (!s) {
          const fresh = await post("", {
            browser: true,
            replace_existing: replaceExisting,
          });
          // Intentionally discard any bearer admin secret; browser auth uses the HttpOnly cookie.
          s = {
            session: fresh.session,
            authority: fresh.authority,
            resumed: false,
            idle_timeout_secs: fresh.idle_timeout_secs,
          };
        }
        if (ended) {
          // Do not close server session on transient React unmount / refresh!
          return;
        }
        ref.current = s;
        setResumed(!!s.resumed);
        const c = await cmd({ op: "catalog" });
        if (ended) return;
        setCatalog(c);
        const initialStatus = await cmd({ op: "status" });
        if (ended) return;
        setStatus(initialStatus);
        if (initialStatus.cursor > 0) {
          const rows = await cmd({ op: "events", from: 0 });
          if (!ended) {
            setEvents(
              rows.events.map((row: EventRow) => ({
                ...row,
                arrived: performance.now(),
              })),
            );
            from = rows.next;
          }
        }
        if (!ended) {
          timer = window.setTimeout(poll, 500);
          for (const [role, entry] of Object.entries<Data>(c.roles)) {
            if (!entry.autostart) continue;
            if (ended || ref.current !== s) break;
            // On resumed sessions, never relaunch workers already registered (even if paused/offline).
            if (s.resumed && initialStatus.agents?.[role]) continue;
            const ws = initialStatus.workers?.[role]?.state;
            if (ws === "ONLINE" || ws === "ENROLLING" || ws === "FAILED") {
              continue;
            }
            void cmd({ op: "launch", role }).catch((e) => {
              if (!ended) setError(String(e));
            });
          }
        }
      } catch (e) {
        if (!ended) setError(String(e));
      }
    }

    void init();

    return () => {
      // Preserve server-side session across browser refresh / navigation.
      ended = true;
      clearTimeout(timer);
    };
  }, [epoch, sessionEnded]);

  async function act(name: string, fn: () => Promise<unknown>) {
    if (busy) return;
    setBusy(name);
    setError("");
    try {
      await fn();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy("");
    }
  }

  async function enable(roles: string[]) {
    const s = ref.current;
    for (const role of roles) {
      if (s !== ref.current) return;
      await cmd({ op: "launch", role });
    }
    for (let i = 0; i < 40; i++) {
      if (s !== ref.current) throw new Error("Session closed");
      const latest = await cmd({ op: "status" });
      if (roles.every((role) => latest.workers[role].state === "ONLINE"))
        return;
      if (roles.some((role) => latest.workers[role].state === "FAILED")) break;
      await new Promise((r) => setTimeout(r, 300));
    }
    throw new Error("Worker did not connect. Check the network and retry.");
  }

  function download(name: string, data: string) {
    const url = URL.createObjectURL(
      new Blob([data], {
        type: name.endsWith(".json") ? "application/json" : "text/plain",
      }),
    );
    const a = document.createElement("a");
    a.href = url;
    a.download = name;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1500);
  }

  async function stop(run: string) {
    try {
      await cmd({ op: "stop", run });
    } catch (e) {
      setError(String(e));
    }
  }

  async function endSession() {
    const s = ref.current;
    ref.current = null;
    if (s) await closeServerSession(s);
    setStatus(undefined);
    setCatalog(undefined);
    setEvents([]);
    setError("");
    setDisconnected(false);
    setResumed(false);
    setSessionEnded(true);
  }

  function reset() {
    explicitNewRef.current = true;
    const prev = ref.current;
    ref.current = null;
    if (prev) void closeServerSession(prev);
    setSessionEnded(false);
    restart((x) => x + 1);
  }

  return {
    cmd,
    act,
    stop,
    enable,
    endSession,
    status,
    events,
    catalog,
    error,
    disconnected,
    resumed,
    sessionEnded,
    busy,
    epoch,
    download,
    authority: ref.current?.authority || "",
    id: ref.current?.session || "",
    dismiss: () => setError(""),
    reset,
  };
}
export type Live = ReturnType<typeof useLive>;
