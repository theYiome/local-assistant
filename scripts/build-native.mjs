import { spawnSync } from "node:child_process";
import {
  mkdirSync,
  statSync,
  existsSync,
  readFileSync,
  writeFileSync,
} from "node:fs";
import { localSigningIdentity } from "./local-signing.mjs";
import { fileURLToPath } from "node:url";
import path from "node:path";
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const dir = path.join(root, "native/macos/bin");
mkdirSync(dir, { recursive: true });
if (process.platform !== "darwin") process.exit(0);
if (process.arch !== "arm64")
  throw new Error(
    "The first bundled wake runtime targets Apple Silicon. Add the matching Sherpa runtime before building Intel macOS.",
  );
const sources = [
  "AssistantBridge.swift",
  "DailyTools.swift",
  "CalendarTools.swift",
  "VoiceController.swift",
  "SpeechWakeDetector.swift",
  "SpeechOutput.swift",
  "VoiceFixture.swift",
].map((name) => path.join(root, "native/macos", name));
const inputs = [
  ...sources,
  "native/macos/VoiceDSP.c",
  "native/macos/VoiceDSP.h",
  "scripts/setup-voice.py",
  "scripts/generate-cues.py",
].map((p) => (p.startsWith("/") ? p : path.join(root, p)));
const info = path.join(root, "apps/desktop/src-tauri/Info.plist");
const binary = path.join(dir, "assistant-bridge");
const identity = localSigningIdentity();
const signingRecord = `${binary}.signing-identity`;
const entitlements = path.join(
  root,
  "apps/desktop/src-tauri/Entitlements.plist",
);
if (
  existsSync(binary) &&
  existsSync(signingRecord) &&
  readFileSync(signingRecord, "utf8") === identity &&
  existsSync(path.join(dir, "voice-assets/attention.wav")) &&
  existsSync(path.join(dir, "voice-assets/encoder.onnx")) &&
  statSync(binary).mtimeMs >
    Math.max(
      ...inputs.map((p) => statSync(p).mtimeMs),
      statSync(info).mtimeMs,
      statSync(entitlements).mtimeMs,
      statSync(fileURLToPath(import.meta.url)).mtimeMs,
    )
)
  process.exit(0);
for (const script of ["setup-voice.py", "generate-cues.py"]) {
  const setup = spawnSync("python3", [path.join(root, "scripts", script)], {
    stdio: "inherit",
  });
  if (setup.status !== 0) process.exit(setup.status ?? 1);
}
const object = path.join(root, "target/voice-deps/VoiceDSP.o");
const compile = spawnSync(
  "xcrun",
  [
    "clang",
    "-std=c11",
    "-O2",
    "-I",
    path.join(root, "target/voice-deps"),
    "-c",
    path.join(root, "native/macos/VoiceDSP.c"),
    "-o",
    object,
  ],
  { stdio: "inherit" },
);
if (compile.status !== 0) process.exit(compile.status ?? 1);
const staticLib = path.join(
  root,
  "target/voice-deps/sherpa-onnx-v1.13.8-osx-arm64-static-no-tts-lib/lib",
);
const libraries = [
  "sherpa-onnx-c-api",
  "sherpa-onnx-core",
  "sherpa-onnx-kaldifst-core",
  "sherpa-onnx-fstfar",
  "sherpa-onnx-fst",
  "kaldi-decoder-core",
  "kaldi-native-fbank-core",
  "kissfft-float",
  "ssentencepiece_core",
  "onnxruntime",
].map((name) => path.join(staticLib, `lib${name}.a`));
const result = spawnSync(
  "xcrun",
  [
    "swiftc",
    "-O",
    "-parse-as-library",
    ...sources,
    object,
    "-import-objc-header",
    path.join(root, "native/macos/VoiceDSP.h"),
    ...libraries,
    "-lc++",
    "-framework",
    "Accelerate",
    "-framework",
    "CoreML",
    "-Xlinker",
    "-dead_strip",
    "-o",
    binary,
    "-Xlinker",
    "-sectcreate",
    "-Xlinker",
    "__TEXT",
    "-Xlinker",
    "__info_plist",
    "-Xlinker",
    info,
  ],
  { stdio: "inherit" },
);
if (result.status !== 0) process.exit(result.status ?? 1);
const sign = spawnSync(
  "codesign",
  [
    "--force",
    "--sign",
    identity,
    "--timestamp=none",
    "--identifier",
    "com.yiome.local-assistant.helper",
    "--options",
    "runtime",
    "--entitlements",
    entitlements,
    binary,
  ],
  {
    stdio: "inherit",
  },
);
if (sign.status === 0) writeFileSync(signingRecord, identity);
process.exit(sign.status ?? 1);
