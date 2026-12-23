import { spawnSync } from "node:child_process";
import { readdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
if (process.platform !== "darwin" || process.arch !== "arm64")
  throw new Error("Native voice tests currently require Apple Silicon macOS.");
function run(command, args, options = {}) {
  const result = spawnSync(command, args, {
    cwd: root,
    stdio: "inherit",
    ...options,
  });
  if (result.status !== 0) process.exit(result.status ?? 1);
  return result;
}
run(process.execPath, ["scripts/build-native.mjs"]);
const lib = path.join(
  root,
  "target/voice-deps/sherpa-onnx-v1.13.8-osx-arm64-static-no-tts-lib/lib",
);
run("xcrun", [
  "clang",
  "-std=c11",
  "-O2",
  "-I",
  "native/macos",
  "scripts/test-voice-dsp.c",
  "target/voice-deps/VoiceDSP.o",
  ...readdirSync(lib)
    .filter((name) => name.endsWith(".a"))
    .map((name) => path.join(lib, name)),
  "-lc++",
  "-framework",
  "Foundation",
  "-framework",
  "Accelerate",
  "-framework",
  "CoreML",
  "-o",
  "target/voice-deps/test-dsp",
]);
const dsp = run(
  "target/voice-deps/test-dsp",
  ["native/macos/bin/voice-assets"],
  { stdio: ["ignore", "pipe", "inherit"], encoding: "utf8" },
);
writeFileSync(
  path.join(root, "research/voice-dsp-regression.json"),
  dsp.stdout,
);
process.stdout.write(dsp.stdout);
const native = run("python3", ["scripts/test-native.py"], {
  stdio: ["ignore", "pipe", "inherit"],
  encoding: "utf8",
});
writeFileSync(
  path.join(root, "research/voice-native-regression.json"),
  native.stdout,
);
process.stdout.write(native.stdout);
run("python3", ["scripts/test-voice.py"]);
run("native/macos/bin/assistant-bridge", ["--voice-text-test"]);
const speechWake = run(
  "native/macos/bin/assistant-bridge",
  ["--speech-wake-test"],
  {
    stdio: ["ignore", "pipe", "inherit"],
    encoding: "utf8",
  },
);
writeFileSync(
  path.join(root, "research/voice-speech-wake-regression.json"),
  speechWake.stdout,
);
process.stdout.write(speechWake.stdout);

const worker = run(
  "native/macos/bin/assistant-bridge",
  [
    "--worker-test",
    "target/voice-fixtures/Samantha-190-Mimi.wav",
    "Mimi or Lulu",
  ],
  { stdio: ["ignore", "pipe", "inherit"], encoding: "utf8" },
);
writeFileSync(
  path.join(root, "research/voice-worker-regression.json"),
  worker.stdout,
);
process.stdout.write(worker.stdout);

const vadWorker = run(
  "native/macos/bin/assistant-bridge",
  ["--vad-worker-test", "target/voice-fixtures/Samantha-190-Mimi.wav", "Mimi"],
  { stdio: ["ignore", "pipe", "inherit"], encoding: "utf8" },
);
writeFileSync(
  path.join(root, "research/voice-vad-worker-regression.json"),
  vadWorker.stdout,
);
process.stdout.write(vadWorker.stdout);
