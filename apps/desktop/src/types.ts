export type Application = { id: string; name: string; path: string };
export type Capability = { id: string; availability: string; reason: string };
export type Action = {
  tool: string;
  app_id?: string;
  percent?: number;
  tool_id?: string;
  arguments?: Record<string, unknown>;
};
export type Plan = { title: string; steps: Action[] };
export type Recipe = {
  id: string;
  phrase: string;
  plan: Plan;
  platform: string;
  source: string;
  uses: number;
  enabled: boolean;
};
export type Run = {
  id: string;
  phrase: string;
  route: string;
  success: boolean;
  detail: string;
  elapsed_ms: number;
  at: number;
};
export type VoiceSettings = {
  enabled: boolean;
  wake_phrase: "Mimi or Lulu" | "Mimi" | "Lulu";
  sensitivity: number;
  audio_feedback: boolean;
  feedback_volume: number;
  input_device: string;
};
export type VoiceStatus = {
  enabled: boolean;
  phase: string;
  capturing?: boolean;
  error?: string | null;
  wake_phrase?: string;
  runtime?: string;
  dropped_samples?: number;
  wake_engine?: string;
  wake_checking?: boolean;
  wake_checks?: number;
  wake_matches?: number;
  wake_activation_ms?: number | null;
  wake_finalization_ms?: number | null;
  wake_audio_ms?: number;
  wake_audio_after_activation_ms?: number;
  wake_result_updates?: number;
  wake_error?: string | null;
  input_level_db?: number;
};
export type SpeechSettings = { voice_id: string; rate: number };
export type SpeechVoice = {
  id: string;
  name: string;
  language: string;
  quality: string;
};
export type SpeechStatus = {
  speaking?: boolean;
  id?: string;
  name?: string;
  language?: string;
  quality?: string;
  rate?: number;
  start_latency_ms?: number | null;
};
export type Snapshot = {
  speech_status?: SpeechStatus;
  platform: string;
  voice_status: VoiceStatus;
  apps: Application[];
  capabilities: Capability[];
  permissions: Partial<
    Record<"microphone" | "speech" | "accessibility", string>
  >;
  memory: { recipes: Recipe[]; runs: Run[] };
  memory_error: string | null;
  discovery_error: string | null;
  settings: {
    model: string;
    speak_replies: boolean;
    planner_provider: "local" | "cloud" | "off";
    local_model: string;
    local_endpoint: string;
    voice: VoiceSettings;
    speech: SpeechSettings;
  };
  has_key: boolean;
  memory_path: string;
};
export type ToolOutput = {
  request_id: string;
  status: string;
  detail: string;
  data: unknown;
  observed_at: string;
  verification: string;
  sources: { id: string; title?: string; url: string }[];
};
export type ToolSpec = {
  id: string;
  description: string;
  adapter: string;
  effect: string;
  availability: string;
  input_schema: {
    properties: Record<
      string,
      {
        type: string;
        enum?: string[];
        minimum?: number;
        maximum?: number;
        maxLength?: number;
      }
    >;
    required: string[];
  };
};
export type Result = {
  outputs?: ToolOutput[];
  request_phrase?: string;
  id: string;
  route: string;
  status: string;
  detail: string;
  elapsed_ms: number;
  proposal: null | {
    id: string;
    phrase: string;
    plan: Plan;
    source: string;
    learnable: boolean;
    voice_target?: string | null;
  };
};

export const tools = [
  ["app.open", "Open application"],
  ["app.quit", "Quit application"],
  ["audio.volume.set", "Set volume"],
  ["display.brightness.set", "Set brightness"],
  ["system.info", "Read system information"],
  ["desktop.reveal", "Show desktop"],
  ["window.minimize", "Minimize window"],
  ["window.close", "Close window"],
] as const;
export function describe(action: Action, apps: Application[]): string {
  if (action.tool === "tool.invoke")
    return `${action.tool_id}: ${JSON.stringify(action.arguments ?? {})}`;
  const name = apps.find((a) => a.id === action.app_id)?.name ?? action.app_id;
  if (action.tool === "app.open") return `Open ${name}`;
  if (action.tool === "app.quit") return `Quit ${name}`;
  if (action.tool === "audio.volume.set")
    return `Set volume to ${action.percent}%`;
  if (action.tool === "display.brightness.set")
    return `Set brightness to ${action.percent}%`;
  return tools.find((t) => t[0] === action.tool)?.[1] ?? action.tool;
}
