import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen as onEvent } from "@tauri-apps/api/event";
import {
  ArrowUp,
  AudioLines,
  BookOpen,
  Check,
  ChevronRight,
  Command,
  Grid2X2,
  Mic,
  Plus,
  RefreshCw,
  Settings2,
  Trash2,
  Volume2,
  X,
  Wrench,
} from "lucide-react";
import {
  describe,
  tools,
  type Action,
  type Result,
  type Snapshot,
  type VoiceSettings,
  type VoiceStatus,
  type SpeechSettings,
  type SpeechVoice,
  type SpeechStatus,
  type ToolSpec,
} from "./types";

type Page = "Assistant" | "Memory" | "Applications" | "Tools" | "Settings";
type ToolConnections = {
  browser_connected?: boolean;
  files_granted?: boolean;
  native?: {
    music_authorized?: boolean;
    spotify_authorized?: boolean;
    calendar_authorized?: boolean;
    brave_key_configured?: boolean;
  };
};
const native = isTauri();
const examples = [
  "system info",
  "what is playing",
  "make it quieter",
  "set a timer for 5 minutes",
];

export default function App() {
  const [toolSpecs, setToolSpecs] = useState<ToolSpec[]>([]);
  const [connections, setConnections] = useState<ToolConnections>({});
  const [toolQuery, setToolQuery] = useState("");
  const [selectedTool, setSelectedTool] = useState<ToolSpec | null>(null);
  const [toolArgs, setToolArgs] = useState<Record<string, unknown>>({});
  const [searchKey, setSearchKey] = useState("");
  const [rootPath, setRootPath] = useState("");
  const [fileRoots, setFileRoots] = useState<{ id: string; path: string }[]>(
    [],
  );
  const [page, setPage] = useState<Page>("Assistant");
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [phrase, setPhrase] = useState("");
  const [busy, setBusy] = useState(false);
  const [recording, setRecording] = useState(false);
  const [error, setError] = useState("");
  const [results, setResults] = useState<Result[]>([]);
  const [teaching, setTeaching] = useState(false);
  const [teachPhrase, setTeachPhrase] = useState("");
  const [steps, setSteps] = useState<Action[]>([{ tool: "system.info" }]);
  const [query, setQuery] = useState("");
  const [model, setModel] = useState("");
  const [provider, setProvider] = useState<"local" | "cloud" | "off">("local");
  const [localModel, setLocalModel] = useState("qwen3.5:4b-q4_K_M");
  const [localEndpoint, setLocalEndpoint] = useState("http://127.0.0.1:11434");
  const [localStatus, setLocalStatus] = useState("");
  const [key, setKey] = useState("");
  const [speak, setSpeak] = useState(false);
  const [speech, setSpeech] = useState<SpeechSettings>({
    voice_id: "",
    rate: 1,
  });
  const [speechVoices, setSpeechVoices] = useState<SpeechVoice[]>([]);
  const [notice, setNotice] = useState("");
  const [voice, setVoice] = useState<VoiceSettings>({
    enabled: false,
    wake_phrase: "Mimi or Lulu",
    sensitivity: 0.5,
    audio_feedback: true,
    feedback_volume: 0.45,
    input_device: "",
  });
  const [devices, setDevices] = useState<{ uid: string; name: string }[]>([]);

  async function refreshTools() {
    const v = await invoke<{ tools: ToolSpec[]; connections: ToolConnections }>(
      "tools_snapshot",
    );
    setToolSpecs(v.tools);
    setConnections(v.connections);
    setSelectedTool((old) =>
      old ? (v.tools.find((t) => t.id === old.id) ?? null) : null,
    );
  }
  async function refresh() {
    if (!native) return;
    const data = await invoke<Snapshot>("snapshot");
    setSnapshot(data);
    void refreshTools().catch(() => {});
    return data;
  }
  useEffect(() => {
    refresh()
      .then((data) => {
        if (data) {
          setModel(data.settings.model);
          setProvider(data.settings.planner_provider);
          setLocalModel(data.settings.local_model);
          setLocalEndpoint(data.settings.local_endpoint);
          setSpeak(data.settings.speak_replies);
          setVoice(data.settings.voice);
          setSpeech(data.settings.speech);
        }
      })
      .catch((e) => setError(String(e)));
    if (!native) return;
    const onFocus = () => {
      void refresh().catch((e) => setError(String(e)));
    };
    window.addEventListener("focus", onFocus);
    void invoke<{ uid: string; name: string }[]>("voice_devices")
      .then(setDevices)
      .catch(() => {});
    void invoke<SpeechVoice[]>("speech_voices")
      .then(setSpeechVoices)
      .catch(() => {});
    void invoke<{ roots: { id: string; path: string }[] }>("file_roots", {})
      .then((v) => setFileRoots(v.roots))
      .catch((e) => setError(String(e)));
    const toolAlerts = onEvent<{ id: string; text: string }>(
      "tool-alert",
      ({ payload }) => {
        setResults((old) =>
          [
            {
              id: payload.id,
              route: "timer",
              status: "completed",
              detail: payload.text,
              proposal: null,
              elapsed_ms: 0,
            },
            ...old,
          ].slice(0, 20),
        );
      },
    );
    const speechErrors = onEvent<string>("speech-error", ({ payload }) =>
      setError(payload),
    );
    const voiceResults = onEvent<Result>("voice-result", ({ payload }) => {
      setResults((old) => [payload, ...old].slice(0, 20));
      void refresh().catch(() => {});
    });
    const subscription = onEvent<{
      event: string;
      text?: string;
      active?: boolean;
      phase?: string;
      enabled?: boolean;
      capturing?: boolean;
      speaking?: boolean;
      error?: string;
    }>("native-event", ({ payload }) => {
      if (payload.event === "transcript" && typeof payload.text === "string")
        setPhrase(payload.text);
      if (payload.event === "speech-state") {
        setSnapshot((old) =>
          old ? { ...old, speech_status: payload as SpeechStatus } : old,
        );
      }
      if (payload.event === "voice-state") {
        setSnapshot((old) =>
          old ? { ...old, voice_status: payload as VoiceStatus } : old,
        );
        if (payload.phase === "blocked" && payload.error)
          setError(payload.error);
      }
    });
    return () => {
      window.removeEventListener("focus", onFocus);
      void subscription.then((unsubscribe) => unsubscribe());
      void voiceResults.then((unsubscribe) => unsubscribe());
      void speechErrors.then((unsubscribe) => unsubscribe());
      void toolAlerts.then((unsubscribe) => unsubscribe());
    };
  }, []);

  async function work(operation: () => Promise<void>) {
    setBusy(true);
    setError("");
    setNotice("");
    try {
      await operation();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }
  function addResult(result: Result, request = phrase) {
    setResults((old) =>
      [{ ...result, request_phrase: request }, ...old].slice(0, 20),
    );
  }
  async function send(text = phrase) {
    if (!text.trim()) return;
    await work(async () => {
      const result = await invoke<Result>("submit", {
        requestId: crypto.randomUUID(),
        phrase: text,
      });
      if (
        result.status === "needs_planner" &&
        snapshot?.settings.planner_provider !== "off" &&
        (snapshot?.settings.planner_provider === "local" || snapshot?.has_key)
      ) {
        try {
          addResult(
            await invoke<Result>("plan_request", { phrase: text }),
            text,
          );
        } catch (e) {
          const detail = String(e);
          addResult(
            detail.includes("cancelled")
              ? {
                  ...result,
                  route: "tools",
                  status: "cancelled",
                  detail: "Cancelled.",
                }
              : { ...result, detail },
            text,
          );
        }
      } else {
        addResult(result, text);
      }
      await refresh();
    });
  }
  async function saveSettings(apiKey: string | null = key || null) {
    await invoke("save_settings", {
      model,
      apiKey,
      speakReplies: speak,
      plannerProvider: provider,
      localModel,
      localEndpoint,
    });
    setKey("");
    await refresh();
  }
  async function applyVoice(next: VoiceSettings) {
    await invoke("save_voice_settings", { settings: next });
    setVoice(next);
    await refresh();
  }
  async function record() {
    if (recording) {
      await invoke("stop_listening").catch((e) => setError(String(e)));
      return;
    }
    setRecording(true);
    setError("");
    try {
      const text = await invoke<string>("listen");
      setPhrase(text);
    } catch (e) {
      setError(String(e));
    } finally {
      setRecording(false);
      await refresh().catch((e) => setError(String(e)));
    }
  }
  function beginTeach(value = phrase) {
    setTeachPhrase(value);
    setSteps([{ tool: "system.info" }]);
    setTeaching(true);
  }
  const apps = snapshot?.apps ?? [];
  const recipes = snapshot?.memory.recipes ?? [];
  const caps = snapshot?.capabilities ?? [];
  function updateStep(index: number, action: Action) {
    setSteps((old) => old.map((a, i) => (i === index ? action : a)));
  }

  return (
    <div className="app-shell">
      <aside className="sidebar">
        <div className="brand">
          <span className="brand-mark">
            <AudioLines size={23} />
          </span>
          <div>Local</div>
        </div>
        <nav>
          {(
            [
              ["Assistant", Command],
              ["Memory", BookOpen],
              ["Applications", Grid2X2],
              ["Tools", Wrench],
              ["Settings", Settings2],
            ] as const
          ).map(([name, Icon]) => (
            <button
              key={name}
              className={page === name ? "nav-item active" : "nav-item"}
              onClick={() => {
                setPage(name);
                setError("");
                setNotice("");
              }}
            >
              <Icon size={18} />
              {name}
              {name === "Memory" && <small>{recipes.length}</small>}
            </button>
          ))}
        </nav>
        <div className="sidebar-bottom">
          <span
            className={`status-dot ${snapshot && !snapshot.discovery_error ? "online" : ""}`}
          />
          <div>
            {snapshot && !snapshot.discovery_error
              ? "Connected"
              : "Disconnected"}
            <small>{snapshot?.platform ?? "Desktop app"}</small>
          </div>
        </div>
      </aside>
      <main>
        <header>
          <h1>{page}</h1>
          {(page === "Assistant" || page === "Memory") && (
            <button disabled={!snapshot || busy} onClick={() => beginTeach("")}>
              <Plus size={15} />
              Teach command
            </button>
          )}
        </header>
        <div className="content">
          {!native && (
            <div className="banner">
              <span>
                Preview only. Run <code>pnpm dev</code> for system controls.
              </span>
            </div>
          )}
          {error && (
            <div role="alert" className="banner error">
              {error}
              <button aria-label="Dismiss error" onClick={() => setError("")}>
                <X size={15} />
              </button>
            </div>
          )}
          {notice && (
            <div role="status" className="banner">
              {notice}
            </div>
          )}
          {(snapshot?.memory_error || snapshot?.discovery_error) && (
            <div className="banner error">
              {snapshot.memory_error || snapshot.discovery_error}
            </div>
          )}

          {page === "Tools" && (
            <>
              <button disabled={busy} onClick={() => void work(refreshTools)}>
                Refresh connections
              </button>
              <section className="settings-card">
                <h2>Media access</h2>
                <p>
                  Allow control of a player once in macOS Automation settings.
                </p>
                <div className="button-row">
                  {[
                    ["com.apple.Music", "Music"],
                    ["com.spotify.client", "Spotify"],
                  ].map(([id, name]) => (
                    <button
                      key={id}
                      disabled={
                        busy ||
                        (name === "Music"
                          ? connections.native?.music_authorized
                          : connections.native?.spotify_authorized)
                      }
                      onClick={() =>
                        void work(async () => {
                          await invoke("connect_media", { playerId: id });
                          setNotice(`${name} connected.`);
                          await refreshTools();
                        })
                      }
                    >
                      {(
                        name === "Music"
                          ? connections.native?.music_authorized
                          : connections.native?.spotify_authorized
                      )
                        ? `${name} connected`
                        : `Connect ${name}`}
                    </button>
                  ))}
                </div>
              </section>
              <section className="settings-card">
                <h2>Web search</h2>
                <p>
                  {connections.native?.brave_key_configured
                    ? "API key saved."
                    : "API key not configured."}
                </p>
                <label>
                  Brave Search API key
                  <input
                    type="password"
                    autoComplete="off"
                    value={searchKey}
                    onChange={(e) => setSearchKey(e.target.value)}
                    placeholder="Enter API key"
                  />
                </label>
                <p>
                  Search queries go to Brave. Weather uses Open-Meteo.
                  Calculations, notes and timers stay local.
                </p>
                <div className="button-row">
                  <button
                    disabled={busy || !searchKey.trim()}
                    onClick={() =>
                      void work(async () => {
                        await invoke("save_search_key", {
                          key: searchKey.trim(),
                        });
                        setSearchKey("");
                        setNotice("Search key saved.");
                        await refreshTools();
                      })
                    }
                  >
                    Save key
                  </button>
                  <button
                    disabled={busy || !connections.native?.brave_key_configured}
                    onClick={() =>
                      void work(async () => {
                        await invoke("save_search_key", { key: "" });
                        setSearchKey("");
                        setNotice("Search key removed.");
                        await refreshTools();
                      })
                    }
                  >
                    Remove key
                  </button>
                </div>
              </section>
              <section className="settings-card">
                <h2>Calendar</h2>
                <p>
                  {connections.native?.calendar_authorized
                    ? "Access allowed."
                    : "Not connected."}
                </p>
                <p>
                  Connecting requests full Calendar access from macOS. Event
                  drafts are saved only after review.
                </p>
                <button
                  disabled={busy || connections.native?.calendar_authorized}
                  onClick={() =>
                    void work(async () => {
                      const ok = await invoke<boolean>("connect_calendar");
                      setNotice(
                        ok
                          ? "Calendar connected."
                          : "Calendar access was not granted.",
                      );
                      await refresh();
                    })
                  }
                >
                  Connect Calendar
                </button>
              </section>
              <section className="settings-card">
                <h2>Browser</h2>
                <p>
                  {connections.browser_connected
                    ? "Extension connected."
                    : "Extension not connected. Load the Local Assistant extension, then click its toolbar button on the page to authorize."}
                </p>
              </section>
              <section className="settings-card">
                <h2>File access</h2>
                <label>
                  Folder path
                  <input
                    value={rootPath}
                    onChange={(e) => setRootPath(e.target.value)}
                    placeholder="/Users/you/Documents/Assistant"
                  />
                </label>
                <button
                  disabled={busy || !rootPath.trim()}
                  onClick={() =>
                    void work(async () => {
                      const v = await invoke<{
                        roots: { id: string; path: string }[];
                      }>("file_roots", { path: rootPath.trim() });
                      setFileRoots(v.roots);
                      setRootPath("");
                      await refreshTools();
                    })
                  }
                >
                  Grant folder access
                </button>
                {fileRoots.map((root) => (
                  <p key={root.id}>
                    {root.path}{" "}
                    <button
                      onClick={() =>
                        void work(async () => {
                          const v = await invoke<{
                            roots: { id: string; path: string }[];
                          }>("file_roots", { revoke: root.id });
                          setFileRoots(v.roots);
                          await refreshTools();
                        })
                      }
                    >
                      Revoke
                    </button>
                  </p>
                ))}
              </section>
              <input
                aria-label="Find tools"
                placeholder="Find a tool…"
                value={toolQuery}
                onChange={(e) => setToolQuery(e.target.value)}
              />
              {selectedTool && (
                <section className="settings-card">
                  <h2>{selectedTool.description}</h2>
                  {Object.entries(selectedTool.input_schema.properties).map(
                    ([name, field]) => (
                      <label key={name}>
                        {name.replaceAll("_", " ")}
                        {selectedTool.input_schema.required.includes(name)
                          ? ""
                          : " (optional)"}
                        {field.enum ? (
                          <select
                            value={String(toolArgs[name] ?? "")}
                            onChange={(e) =>
                              setToolArgs({
                                ...toolArgs,
                                [name]: e.target.value,
                              })
                            }
                          >
                            <option value="">Select…</option>
                            {field.enum.map((v) => (
                              <option key={v}>{v}</option>
                            ))}
                          </select>
                        ) : field.type === "boolean" ? (
                          <select
                            value={String(toolArgs[name] ?? "")}
                            onChange={(e) =>
                              setToolArgs({
                                ...toolArgs,
                                [name]: e.target.value === "true",
                              })
                            }
                          >
                            <option value="">Select…</option>
                            <option value="true">Yes</option>
                            <option value="false">No</option>
                          </select>
                        ) : (
                          <input
                            type={
                              field.type === "integer" ||
                              field.type === "number"
                                ? "number"
                                : "text"
                            }
                            min={field.minimum}
                            max={field.maximum}
                            maxLength={field.maxLength}
                            value={String(toolArgs[name] ?? "")}
                            onChange={(e) => {
                              const next = { ...toolArgs };
                              if (!e.target.value) delete next[name];
                              else
                                next[name] =
                                  field.type === "integer" ||
                                  field.type === "number"
                                    ? Number(e.target.value)
                                    : e.target.value;
                              setToolArgs(next);
                            }}
                          />
                        )}
                      </label>
                    ),
                  )}
                  <div className="button-row">
                    <button
                      disabled={
                        busy || selectedTool.availability !== "available"
                      }
                      onClick={() =>
                        void work(async () => {
                          const r = await invoke<Result>("run_tool", {
                            requestId: crypto.randomUUID(),
                            call: {
                              tool_id: selectedTool.id,
                              arguments: toolArgs,
                            },
                          });
                          addResult(r, selectedTool.description);
                          setPage("Assistant");
                          await refresh();
                        })
                      }
                    >
                      Run
                    </button>
                    <button onClick={() => setSelectedTool(null)}>Close</button>
                  </div>
                </section>
              )}
              {toolSpecs
                .filter((t) =>
                  (t.id + " " + t.description)
                    .toLowerCase()
                    .includes(toolQuery.toLowerCase()),
                )
                .map((t) => (
                  <article className="result-card" key={t.id}>
                    <div className="result-top">
                      <strong>{t.id}</strong>
                      <span>
                        {t.availability.replaceAll("_", " ")} ·{" "}
                        {t.effect.replaceAll("_", " ")}
                      </span>
                    </div>
                    <p>{t.description}</p>
                    <button
                      disabled={t.availability !== "available" || busy}
                      onClick={() => {
                        setSelectedTool(t);
                        setToolArgs({});
                      }}
                    >
                      Configure
                    </button>
                  </article>
                ))}
            </>
          )}
          {page === "Assistant" && (
            <>
              <div className="command-card">
                <div className="card-label">
                  <AudioLines size={18} />
                  <span>Command</span>
                  <small>
                    {recording
                      ? "Listening…"
                      : busy
                        ? "Working…"
                        : snapshot?.voice_status?.enabled
                          ? `${snapshot.voice_status.wake_phrase ?? voice.wake_phrase} · ${snapshot.voice_status.phase}`
                          : "Ready"}
                  </small>
                </div>
                <form
                  onSubmit={(e) => {
                    e.preventDefault();
                    void send();
                  }}
                >
                  <textarea
                    aria-label="Command"
                    placeholder="Enter a command…"
                    value={phrase}
                    onChange={(e) => setPhrase(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" && !e.shiftKey) {
                        e.preventDefault();
                        if (!busy && !recording && native) void send();
                      }
                    }}
                    rows={2}
                    maxLength={1000}
                  />
                  <div className="composer-bottom">
                    <button
                      type="button"
                      className={`voice-button ${recording ? "recording" : ""}`}
                      disabled={!snapshot || busy}
                      onClick={() => void record()}
                    >
                      <Mic size={17} />
                      {recording ? "Stop listening" : "Use voice"}
                    </button>
                    <span>Enter to run · Push-to-talk fills the command</span>
                    <button
                      type="button"
                      disabled={!snapshot || busy || recording}
                      onClick={() =>
                        void work(async () => {
                          await applyVoice({
                            ...voice,
                            enabled: !snapshot?.voice_status?.enabled,
                          });
                        })
                      }
                    >
                      {snapshot?.voice_status?.enabled
                        ? "Mute microphone"
                        : "Enable wake listening"}
                    </button>
                    {(busy || snapshot?.speech_status?.speaking) && (
                      <button
                        type="button"
                        onClick={() =>
                          void invoke<Result>("run_tool", {
                            requestId: crypto.randomUUID(),
                            call: { tool_id: "assistant.stop", arguments: {} },
                          })
                            .then((r) => addResult(r, "Stop"))
                            .catch((e) => setError(String(e)))
                        }
                      >
                        Stop
                      </button>
                    )}
                    {snapshot?.speech_status?.speaking && (
                      <button
                        type="button"
                        onClick={() =>
                          void invoke("stop_speaking").catch((e) =>
                            setError(String(e)),
                          )
                        }
                      >
                        Stop speaking
                      </button>
                    )}
                    <button
                      className="send-button"
                      type="submit"
                      aria-label="Run command"
                      disabled={
                        !snapshot || busy || recording || !phrase.trim()
                      }
                    >
                      <ArrowUp size={20} />
                    </button>
                  </div>
                </form>
              </div>
              <div className="suggestions">
                {examples.map((text) => (
                  <button key={text} onClick={() => setPhrase(text)}>
                    {text}
                    <ChevronRight size={12} />
                  </button>
                ))}
              </div>
              {results.length > 0 && (
                <section>
                  <div className="section-heading">
                    <h2>Results</h2>
                  </div>
                  {results.map((r) => (
                    <article className="result-card" key={r.id}>
                      <div className="result-top">
                        <span className={`route-badge ${r.route}`}>
                          {r.route === "builtin"
                            ? "LOCAL COMMAND"
                            : r.route === "learned"
                              ? "LOCAL MEMORY"
                              : r.route === "local_model"
                                ? "LOCAL MODEL"
                                : r.route.toUpperCase()}
                        </span>
                        <span>
                          {r.elapsed_ms > 0 ? `${r.elapsed_ms} ms · ` : ""}
                          {r.status.replaceAll("_", " ")}
                        </span>
                      </div>
                      <p className="result-detail">{r.detail}</p>
                      {r.outputs
                        ?.flatMap((o) => o.sources)
                        .map((source) => (
                          <button
                            key={source.id}
                            onClick={() =>
                              void invoke("open_tool_source", {
                                sourceId: source.id,
                              }).catch((e) => setError(String(e)))
                            }
                          >
                            {source.title || new URL(source.url).hostname}
                          </button>
                        ))}
                      {r.outputs?.map((o, i) => {
                        const d = o.data as Record<string, unknown>;
                        return d && typeof d === "object" && d.draft_id ? (
                          <p key={i}>
                            {String(d.title)} · {String(d.start)} –{" "}
                            {String(d.end)} · {String(d.calendar)}
                          </p>
                        ) : null;
                      })}
                      {!!r.outputs?.length && (
                        <details>
                          <summary>Details</summary>
                          <pre
                            style={{
                              whiteSpace: "pre-wrap",
                              overflowWrap: "anywhere",
                            }}
                          >
                            {JSON.stringify(
                              r.outputs.map((o) => ({
                                data: o.data,
                                observed_at: o.observed_at,
                                verification: o.verification,
                              })),
                              null,
                              2,
                            )}
                          </pre>
                        </details>
                      )}
                      <button
                        className="icon-button"
                        aria-label="Read reply aloud"
                        title="Read reply aloud"
                        disabled={!native}
                        onClick={() =>
                          void invoke("speak", {
                            text: r.proposal
                              ? `Review ${r.proposal.plan.title} in the app.`
                              : r.detail,
                          }).catch((e) => setError(String(e)))
                        }
                      >
                        <Volume2 size={16} />
                      </button>
                      {r.proposal && (
                        <>
                          <h3>{r.proposal.plan.title}</h3>
                          {r.proposal.voice_target &&
                            r.proposal.plan.steps.some((a) =>
                              a.tool.startsWith("window."),
                            ) && (
                              <p>
                                Window actions target the window active when you
                                spoke.
                              </p>
                            )}
                          <ol className="step-list">
                            {r.proposal.plan.steps.map((a, i) => (
                              <li key={i}>{describe(a, apps)}</li>
                            ))}
                          </ol>
                          <div className="button-row">
                            <button
                              disabled={busy || r.status !== "proposal"}
                              onClick={() =>
                                void work(async () => {
                                  const result = await invoke<Result>(
                                    "run_proposal",
                                    {
                                      proposalId: r.proposal!.id,
                                      learn: false,
                                    },
                                  );
                                  setResults((old) =>
                                    old.map((x) =>
                                      x.id === r.id
                                        ? { ...x, status: "used" }
                                        : x,
                                    ),
                                  );
                                  addResult(result);
                                  await refresh();
                                })
                              }
                            >
                              Run once
                            </button>
                            <button
                              className="primary"
                              disabled={
                                busy ||
                                !r.proposal.learnable ||
                                r.status !== "proposal"
                              }
                              onClick={() =>
                                void work(async () => {
                                  const result = await invoke<Result>(
                                    "run_proposal",
                                    { proposalId: r.proposal!.id, learn: true },
                                  );
                                  setResults((old) =>
                                    old.map((x) =>
                                      x.id === r.id
                                        ? { ...x, status: "used" }
                                        : x,
                                    ),
                                  );
                                  addResult(result);
                                  await refresh();
                                })
                              }
                            >
                              <Check size={15} />
                              Run & learn
                            </button>
                          </div>
                          {!r.proposal.learnable && (
                            <p className="hint">
                              Cannot save this phrase or these actions as an
                              automatic command.
                            </p>
                          )}
                        </>
                      )}
                      {r.status === "needs_planner" && (
                        <div className="button-row">
                          <button onClick={() => beginTeach()}>
                            Teach command
                          </button>
                          <button onClick={() => setPage("Settings")}>
                            Connect planner
                          </button>
                        </div>
                      )}
                      {snapshot?.has_key &&
                        r.request_phrase &&
                        ((r.route === "local_model" && r.status === "answer") ||
                          r.status === "needs_planner") && (
                          <div className="button-row">
                            <button
                              disabled={busy}
                              onClick={() =>
                                void work(async () => {
                                  addResult(
                                    await invoke<Result>("plan_request", {
                                      phrase: r.request_phrase,
                                      provider: "cloud",
                                    }),
                                    r.request_phrase,
                                  );
                                })
                              }
                            >
                              Ask cloud planner
                            </button>
                          </div>
                        )}
                    </article>
                  ))}
                </section>
              )}
              {snapshot &&
                snapshot.memory.runs.length > 0 &&
                results.length === 0 && (
                  <section>
                    <div className="section-heading">
                      <h2>Recent commands</h2>
                    </div>
                    {snapshot.memory.runs.slice(0, 5).map((run) => (
                      <div className="activity" key={run.id}>
                        <span
                          className={`activity-dot ${run.success ? "success" : ""}`}
                        />
                        <div>
                          <strong>{run.phrase}</strong>
                          <small>
                            {run.route} · {run.elapsed_ms} ms ·{" "}
                            {new Date(run.at).toLocaleTimeString([], {
                              hour: "2-digit",
                              minute: "2-digit",
                            })}
                          </small>
                        </div>
                        <span>
                          {run.success ? "Completed" : "Needs attention"}
                        </span>
                      </div>
                    ))}
                  </section>
                )}
            </>
          )}

          {page === "Memory" && (
            <>
              {!recipes.length && (
                <div className="empty-state">
                  <BookOpen size={30} />
                  <h2>No saved commands.</h2>
                  <button
                    disabled={!snapshot || busy}
                    className="primary"
                    onClick={() => beginTeach("check my computer")}
                  >
                    Teach a command
                  </button>
                </div>
              )}
              {recipes.map((r) => (
                <article className="recipe-card" key={r.id}>
                  <div className="result-top">
                    <span className="route-badge learned">
                      {r.source.toUpperCase()} → LOCAL
                    </span>
                    <span>
                      {r.uses} replays · {r.platform}
                    </span>
                  </div>
                  <h2>“{r.phrase}”</h2>
                  <ol className="step-list">
                    {r.plan.steps.map((a, i) => (
                      <li key={i}>{describe(a, apps)}</li>
                    ))}
                  </ol>
                  <div className="button-row">
                    <label className="checkbox">
                      <input
                        type="checkbox"
                        checked={r.enabled}
                        disabled={busy}
                        onChange={(e) =>
                          void work(async () => {
                            await invoke("set_recipe_enabled", {
                              id: r.id,
                              enabled: e.target.checked,
                            });
                            await refresh();
                          })
                        }
                      />
                      Enabled
                    </label>
                    <button
                      disabled={busy || !r.enabled}
                      onClick={() => {
                        setPage("Assistant");
                        setPhrase(r.phrase);
                      }}
                    >
                      Use phrase
                    </button>
                    <button
                      className="icon-button"
                      aria-label={`Delete ${r.phrase}`}
                      disabled={busy}
                      onClick={() =>
                        void work(async () => {
                          await invoke("remove_recipe", { id: r.id });
                          await refresh();
                        })
                      }
                    >
                      <Trash2 size={16} />
                    </button>
                  </div>
                </article>
              ))}
              {snapshot && (
                <p className="hint path">Memory file: {snapshot.memory_path}</p>
              )}
            </>
          )}

          {page === "Applications" && (
            <>
              <div className="list-toolbar">
                <input
                  aria-label="Search applications"
                  placeholder="Search applications…"
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                />
                <button
                  disabled={!snapshot || busy}
                  onClick={() =>
                    void work(async () => {
                      await invoke("refresh_catalog");
                      await refresh();
                    })
                  }
                >
                  <RefreshCw size={15} />
                  Refresh discovery
                </button>
              </div>
              <div className="app-list">
                {apps
                  .filter((a) =>
                    `${a.name} ${a.id}`
                      .toLowerCase()
                      .includes(query.toLowerCase()),
                  )
                  .map((a) => (
                    <div className="app-row" key={a.id}>
                      <span className="app-icon">
                        <Grid2X2 size={19} />
                      </span>
                      <div>
                        <strong>{a.name}</strong>
                        <small>{a.path}</small>
                        <code>{a.id}</code>
                      </div>
                      <button
                        disabled={busy}
                        onClick={() => {
                          setPhrase(`open ${a.name}`);
                          setPage("Assistant");
                        }}
                      >
                        Use <ChevronRight size={13} />
                      </button>
                    </div>
                  ))}
              </div>
            </>
          )}

          {page === "Settings" && (
            <>
              <section className="settings-card">
                <h2>Planner</h2>
                <label>
                  Unmatched commands
                  <select
                    value={provider}
                    onChange={(e) =>
                      setProvider(e.target.value as typeof provider)
                    }
                  >
                    <option value="local">Local model</option>
                    <option value="cloud">Cloud model</option>
                    <option value="off">Manual teaching only</option>
                  </select>
                </label>
                <label>
                  Local model
                  <input
                    value={localModel}
                    onChange={(e) => {
                      setLocalModel(e.target.value);
                      setLocalStatus("");
                    }}
                  />
                </label>
                <label>
                  Ollama address
                  <input
                    value={localEndpoint}
                    onChange={(e) => {
                      setLocalEndpoint(e.target.value);
                      setLocalStatus("");
                    }}
                  />
                </label>
                <p>
                  Local requests stay on this computer. Plans require review.
                </p>
                <div className="button-row">
                  <button
                    className="primary"
                    disabled={!snapshot || busy}
                    onClick={() =>
                      void work(async () => {
                        await saveSettings();
                        setNotice("Settings saved.");
                      })
                    }
                  >
                    Save settings
                  </button>
                  <button
                    disabled={!snapshot || busy}
                    onClick={() =>
                      void work(async () => {
                        await saveSettings();
                        const status = await invoke<{
                          ready: boolean;
                          detail: string;
                          version: string;
                        }>("check_local_planner");
                        setLocalStatus(
                          `${status.detail} · Ollama ${status.version}`,
                        );
                      })
                    }
                  >
                    <RefreshCw size={14} />
                    Check connection
                  </button>
                </div>
                {localStatus && <p role="status">{localStatus}</p>}
              </section>
              <section className="settings-card">
                <div className="section-heading">
                  <h2>Voice</h2>
                  <span>{snapshot?.voice_status?.phase ?? "off"}</span>
                </div>
                <p>
                  Say “Mimi, system info” in one phrase. Wake listening submits
                  commands automatically. New model actions require review.
                  Audio stays on this Mac; selected cloud planning can receive
                  the command text.
                </p>
                {snapshot?.voice_status?.enabled && (
                  <details>
                    <summary>Microphone diagnostics</summary>
                    <p>
                      Wake detector:{" "}
                      {snapshot.voice_status.wake_engine ===
                      "apple_on_device_vad"
                        ? "Apple on-device streaming speech"
                        : "Sherpa"}
                      {" · "}Input:{" "}
                      {Math.round(snapshot.voice_status.input_level_db ?? -120)}{" "}
                      dB
                      {" · "}Wake checks:{" "}
                      {snapshot.voice_status.wake_checks ?? 0}
                      {" · "}Matches: {snapshot.voice_status.wake_matches ?? 0}
                      {snapshot.voice_status.wake_activation_ms != null &&
                        ` · Wake from speech onset: ${Math.round(snapshot.voice_status.wake_activation_ms)} ms`}
                      {snapshot.voice_status.wake_finalization_ms != null &&
                        ` · Finalization: ${Math.round(snapshot.voice_status.wake_finalization_ms)} ms`}
                      {` · Stream: ${Math.round(snapshot.voice_status.wake_audio_ms ?? 0)} ms · After wake: ${Math.round(snapshot.voice_status.wake_audio_after_activation_ms ?? 0)} ms · Updates: ${snapshot.voice_status.wake_result_updates ?? 0}`}
                      {snapshot.voice_status.wake_error &&
                        ` · ${snapshot.voice_status.wake_error}`}
                    </p>
                  </details>
                )}
                <label>
                  Wake phrase
                  <select
                    value={voice.wake_phrase}
                    onChange={(e) =>
                      setVoice({
                        ...voice,
                        wake_phrase: e.target
                          .value as VoiceSettings["wake_phrase"],
                      })
                    }
                  >
                    <option>Mimi or Lulu</option>
                    <option>Mimi</option>
                    <option>Lulu</option>
                  </select>
                </label>
                <label>
                  Microphone
                  <select
                    value={voice.input_device}
                    onChange={(e) =>
                      setVoice({ ...voice, input_device: e.target.value })
                    }
                  >
                    <option value="">System default</option>
                    {devices.map((device) => (
                      <option key={device.uid} value={device.uid}>
                        {device.name}
                      </option>
                    ))}
                  </select>
                </label>
                {voice.wake_phrase === "Lulu" && (
                  <>
                    <label>
                      Sensitivity · {Math.round(voice.sensitivity * 100)}%
                      <input
                        type="range"
                        min="0"
                        max="1"
                        step="0.05"
                        value={voice.sensitivity}
                        onChange={(e) =>
                          setVoice({
                            ...voice,
                            sensitivity: Number(e.target.value),
                          })
                        }
                      />
                    </label>
                    <p>
                      Higher sensitivity detects more wakes and may trigger more
                      often on other speech.
                    </p>
                  </>
                )}
                <label className="checkbox">
                  <input
                    type="checkbox"
                    checked={voice.audio_feedback}
                    onChange={(e) =>
                      setVoice({ ...voice, audio_feedback: e.target.checked })
                    }
                  />
                  Confirmation sounds
                </label>
                <label>
                  Sound volume · {Math.round(voice.feedback_volume * 100)}%
                  <input
                    type="range"
                    min="0"
                    max="1"
                    step="0.05"
                    value={voice.feedback_volume}
                    onChange={(e) =>
                      setVoice({
                        ...voice,
                        feedback_volume: Number(e.target.value),
                      })
                    }
                  />
                </label>
                <div className="button-row">
                  <button
                    className="primary"
                    disabled={!snapshot || busy || recording}
                    onClick={() =>
                      void work(async () => {
                        await applyVoice({
                          ...voice,
                          enabled: !!snapshot?.voice_status?.enabled,
                        });
                        setNotice("Voice settings saved.");
                      })
                    }
                  >
                    Save voice settings
                  </button>
                  <button
                    disabled={!snapshot || busy || recording}
                    onClick={() =>
                      void work(async () => {
                        await applyVoice({
                          ...voice,
                          enabled: !snapshot?.voice_status?.enabled,
                        });
                      })
                    }
                  >
                    {snapshot?.voice_status?.enabled
                      ? "Mute microphone"
                      : "Enable wake listening"}
                  </button>
                  <button
                    disabled={!snapshot || busy}
                    onClick={() =>
                      void work(async () => {
                        setDevices(await invoke("voice_devices"));
                      })
                    }
                  >
                    <RefreshCw size={14} />
                    Microphones
                  </button>
                </div>
                <div className="button-row">
                  {(
                    [
                      ["wake", "Wake"],
                      ["accepted", "Recognized"],
                      ["success", "Completed"],
                      ["failure", "Failed"],
                      ["attention", "Needs attention"],
                    ] as const
                  ).map(([cue, label]) => (
                    <button
                      key={cue}
                      disabled={!snapshot || busy}
                      onClick={() =>
                        void work(async () => {
                          await applyVoice({
                            ...voice,
                            enabled: !!snapshot?.voice_status?.enabled,
                          });
                          await invoke("preview_feedback", { cue });
                        })
                      }
                    >
                      {label}
                    </button>
                  ))}
                </div>
                {snapshot?.voice_status?.error && (
                  <p role="alert">{snapshot.voice_status.error}</p>
                )}
              </section>
              <section className="settings-card">
                <div className="section-heading">
                  <h2>Speech</h2>
                  <span>
                    {snapshot?.speech_status?.speaking ? "Speaking" : "Local"}
                  </span>
                </div>
                <label className="checkbox">
                  <input
                    type="checkbox"
                    checked={speak}
                    onChange={(e) => setSpeak(e.target.checked)}
                  />
                  Read replies aloud
                </label>
                <label>
                  Voice
                  <select
                    value={speech.voice_id}
                    onChange={(e) =>
                      setSpeech({ ...speech, voice_id: e.target.value })
                    }
                  >
                    <option value="">
                      Automatic · highest installed English quality
                    </option>
                    {speechVoices.map((v) => (
                      <option value={v.id} key={v.id}>
                        {v.name} · {v.language} · {v.quality}
                      </option>
                    ))}
                  </select>
                </label>
                <label>
                  Speech speed · {speech.rate.toFixed(2)}×
                  <input
                    type="range"
                    min="0.75"
                    max="1.5"
                    step="0.05"
                    value={speech.rate}
                    onChange={(e) =>
                      setSpeech({ ...speech, rate: Number(e.target.value) })
                    }
                  />
                </label>
                <div className="button-row">
                  <button
                    className="primary"
                    disabled={!snapshot || busy}
                    onClick={() =>
                      void work(async () => {
                        await invoke("save_speech_settings", {
                          settings: speech,
                          speakReplies: speak,
                        });
                        await refresh();
                        setNotice("Speech settings saved.");
                      })
                    }
                  >
                    Save speech settings
                  </button>
                  <button
                    disabled={!snapshot || busy}
                    onClick={() =>
                      void work(async () => {
                        await invoke("preview_speech", { settings: speech });
                      })
                    }
                  >
                    Preview voice
                  </button>
                  <button
                    disabled={!snapshot}
                    onClick={() =>
                      void invoke("stop_speaking").catch((e) =>
                        setError(String(e)),
                      )
                    }
                  >
                    Stop speaking
                  </button>
                </div>
              </section>
              <section className="settings-card">
                <h2>Cloud planner</h2>
                <p>
                  Cloud requests send the command, selected app names and IDs,
                  and related recipes to Anthropic.
                </p>
                <label>
                  Anthropic API key{" "}
                  <span>
                    {snapshot?.has_key
                      ? "Saved in macOS Keychain"
                      : "Not connected"}
                  </span>
                  <input
                    type="password"
                    autoComplete="off"
                    value={key}
                    placeholder="Enter a key to connect or replace"
                    onChange={(e) => setKey(e.target.value)}
                  />
                </label>
                <label>
                  Cloud model
                  <input
                    value={model}
                    onChange={(e) => setModel(e.target.value)}
                    placeholder="Model ID"
                  />
                </label>
                <div className="button-row">
                  <button
                    className="primary"
                    disabled={!snapshot || busy}
                    onClick={() =>
                      void work(async () => {
                        await saveSettings();
                        setNotice("Settings saved.");
                      })
                    }
                  >
                    Save cloud settings
                  </button>
                  {snapshot?.has_key && (
                    <button
                      disabled={busy}
                      onClick={() =>
                        void work(async () => {
                          await saveSettings("");
                          setNotice("Planner key removed.");
                        })
                      }
                    >
                      Disconnect planner
                    </button>
                  )}
                </div>
              </section>
              <section className="settings-card">
                <div className="section-heading">
                  <h2>Permissions</h2>
                  <button
                    disabled={!snapshot || busy}
                    onClick={() =>
                      void work(async () => {
                        await refresh();
                      })
                    }
                  >
                    <RefreshCw size={14} />
                    Refresh
                  </button>
                </div>
                <div className="permissions-list">
                  {(
                    [
                      ["microphone", "Microphone"],
                      ["speech", "Speech recognition"],
                      ["accessibility", "Window control"],
                    ] as const
                  ).map(([target, label]) => {
                    const status = snapshot?.permissions?.[target] ?? "unknown";
                    const labelStatus: Record<string, string> = {
                      authorized: "Allowed",
                      denied: "Denied",
                      restricted: "Restricted",
                      not_determined: "Not requested",
                      unknown: "Unknown",
                    };
                    return (
                      <div className="permission-row" key={target}>
                        <strong>{label}</strong>
                        <span
                          className={
                            status === "authorized"
                              ? "permission-allowed"
                              : "permission-missing"
                          }
                        >
                          {labelStatus[status] ?? status}
                        </span>
                        <button
                          disabled={!snapshot || busy}
                          onClick={() =>
                            void work(async () => {
                              await invoke("open_privacy_settings", { target });
                            })
                          }
                        >
                          Open settings
                        </button>
                      </div>
                    );
                  })}
                </div>
              </section>
              <section className="settings-card">
                <h2>Controls</h2>
                <div className="capabilities">
                  {caps
                    .filter((c) => tools.some(([tool]) => tool === c.id))
                    .map((c) => (
                      <div
                        key={tools.find(([tool]) => tool === c.id)?.[1] ?? c.id}
                      >
                        <span
                          className={`status-dot ${c.availability === "available" ? "online" : ""}`}
                        />
                        <div>
                          <strong>
                            {tools.find(([tool]) => tool === c.id)?.[1] ?? c.id}
                          </strong>
                          <small>{c.reason}</small>
                        </div>
                        <span>{c.availability.replaceAll("_", " ")}</span>
                      </div>
                    ))}
                </div>
              </section>
            </>
          )}
        </div>
      </main>
      {teaching && (
        <div className="modal-backdrop">
          <section
            className="modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="teach-title"
          >
            <div className="section-heading">
              <h2 id="teach-title">Teach command</h2>
              <button
                aria-label="Close teaching"
                className="icon-button"
                onClick={() => setTeaching(false)}
              >
                <X size={19} />
              </button>
            </div>
            <p>The phrase is saved only after every action completes.</p>
            <label>
              When I say
              <input
                aria-label="Recipe phrase"
                value={teachPhrase}
                onChange={(e) => setTeachPhrase(e.target.value)}
                placeholder="check my computer"
                maxLength={300}
              />
            </label>
            <div className="teach-steps">
              {steps.map((action, index) => (
                <div className="teach-step" key={index}>
                  <span className="step-number">{index + 1}</span>
                  <div>
                    <select
                      aria-label={`Action ${index + 1}`}
                      value={action.tool}
                      onChange={(e) =>
                        updateStep(index, {
                          tool: e.target.value,
                          ...(e.target.value.startsWith("app.")
                            ? { app_id: apps[0]?.id ?? "" }
                            : e.target.value.endsWith(".set")
                              ? { percent: 30 }
                              : {}),
                        })
                      }
                    >
                      {tools
                        .filter(([tool]) =>
                          caps.some(
                            (c) =>
                              c.id === tool && c.availability === "available",
                          ),
                        )
                        .map(([tool, name]) => (
                          <option value={tool} key={tool}>
                            {name}
                          </option>
                        ))}
                    </select>
                    {action.tool.startsWith("app.") && (
                      <select
                        aria-label={`Application ${index + 1}`}
                        value={action.app_id}
                        onChange={(e) =>
                          updateStep(index, {
                            ...action,
                            app_id: e.target.value,
                          })
                        }
                      >
                        {apps.map((a) => (
                          <option key={a.id} value={a.id}>
                            {a.name}
                          </option>
                        ))}
                      </select>
                    )}
                    {action.tool.endsWith(".set") && (
                      <label className="range-label">
                        <input
                          aria-label={`Percentage ${index + 1}`}
                          type="range"
                          min="0"
                          max="100"
                          value={action.percent}
                          onChange={(e) =>
                            updateStep(index, {
                              ...action,
                              percent: Number(e.target.value),
                            })
                          }
                        />
                        {action.percent}%
                      </label>
                    )}
                  </div>
                  <button
                    className="icon-button"
                    aria-label={`Remove action ${index + 1}`}
                    disabled={steps.length === 1}
                    onClick={() =>
                      setSteps((old) => old.filter((_, i) => i !== index))
                    }
                  >
                    <Trash2 size={16} />
                  </button>
                </div>
              ))}
            </div>
            <button
              className="text-button"
              disabled={steps.length >= 6}
              onClick={() =>
                setSteps((old) => [...old, { tool: "system.info" }])
              }
            >
              <Plus size={15} />
              Add action
            </button>
            <div className="modal-footer">
              <button onClick={() => setTeaching(false)}>Cancel</button>
              <button
                className="primary"
                disabled={busy || !teachPhrase.trim()}
                onClick={() =>
                  void work(async () => {
                    const r = await invoke<Result>("teach", {
                      phrase: teachPhrase,
                      plan: { title: teachPhrase, steps },
                    });
                    addResult(r);
                    setTeaching(false);
                    setPage("Assistant");
                  })
                }
              >
                Review actions <ChevronRight size={15} />
              </button>
            </div>
          </section>
        </div>
      )}
    </div>
  );
}
