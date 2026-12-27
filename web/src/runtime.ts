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
type Session = { session: string; admin: string; authority: string };
async function post(path: string, body: Data, token?: string, raw = false) {
  const res = await fetch("/live" + path, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      ...(token ? { Authorization: "Bearer " + token } : {}),
    },
    body: JSON.stringify(body),
    signal: AbortSignal.timeout(8500),
  });
  if (!res.ok) {
    const e = await res.json().catch(() => ({}));
    throw new Error(e.error || "Request failed (" + res.status + ")");
  }
  return raw ? res.text() : res.json();
}
function close(s: Session) {
  void fetch("/live/" + s.session + "/control", {
    method: "POST",
    headers: {
      Authorization: "Bearer " + s.admin,
      "Content-Type": "application/json",
    },
    body: '{"op":"close"}',
    keepalive: true,
  }).catch(() => {});
}
export function useLive() {
  const ref = useRef<Session | null>(null);
  const [status, setStatus] = useState<Data>(),
    [catalog, setCatalog] = useState<Data>(),
    [events, setEvents] = useState<EventRow[]>([]),
    [error, setError] = useState(""),
    [disconnected, setDisconnected] = useState(false),
    [busy, setBusy] = useState(""),
    [epoch, restart] = useState(0);
  const cmd = (request: Data, raw = false) => {
    const s = ref.current;
    if (!s) throw new Error("Open a new sandbox to reconnect.");
    return post("/" + s.session + "/control", request, s.admin, raw);
  };
  useEffect(() => {
    let ended = false,
      timer = 0,
      from = 0;
    setStatus(undefined);
    setCatalog(undefined);
    setError("");
    setEvents([]);
    setDisconnected(false);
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
      } catch (e) {
        if (!ended) {
          setDisconnected(true);
          setError(String(e));
        }
      }
      if (!ended) timer = window.setTimeout(poll, 500);
    }
    async function init() {
      try {
        const s: Session = await post("", { browser: true });
        if (ended) {
          close(s);
          return;
        }
        ref.current = s;
        const c = await cmd({ op: "catalog" });
        if (!ended) {
          setCatalog(c);
          void poll();
          // Autonomously launch the 6 predefined honest workers so they self-enroll via /enroll + attestation.
          for (const role of [
            "coach",
            "analyst",
            "specialist",
            "fin",
            "supply",
            "dock",
          ]) {
            if (ended || ref.current !== s) break;
            void cmd({ op: "launch", role }).catch(() => {});
          }
        }
      } catch (e) {
        if (!ended) setError(String(e));
      }
    }
    void init();
    function end() {
      ended = true;
      clearTimeout(timer);
      if (ref.current) {
        close(ref.current);
        ref.current = null;
      }
    }
    window.addEventListener("pagehide", end);
    function show(e: PageTransitionEvent) {
      if (e.persisted) restart((x) => x + 1);
    }
    window.addEventListener("pageshow", show);
    return () => {
      end();
      window.removeEventListener("pagehide", end);
      window.removeEventListener("pageshow", show);
    };
  }, [epoch]);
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
  return {
    cmd,
    act,
    stop,
    enable,
    status,
    events,
    catalog,
    error,
    disconnected,
    busy,
    epoch,
    download,
    authority: ref.current?.authority || "",
    id: ref.current?.session || "",
    dismiss: () => setError(""),
    reset: () => restart((x) => x + 1),
  };
}
export type Live = ReturnType<typeof useLive>;
