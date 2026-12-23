export function desktopArguments(action, extra = []) {
  const development =
    action === "dev" || (action === "build" && extra.includes("--debug"));
  return [
    "--filter",
    "@local-assistant/desktop",
    "tauri",
    action,
    ...(development ? ["--config", "src-tauri/tauri.dev.conf.json"] : []),
    ...extra,
  ];
}
