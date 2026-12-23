// Managed local-only Ollama setup. Does not create a login item or alter shell profiles.
import { createHash } from "node:crypto";
import {
  existsSync,
  mkdirSync,
  readFileSync,
  writeFileSync,
  symlinkSync,
  lstatSync,
} from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { spawn, spawnSync } from "node:child_process";

const version = "0.40.6";
const digest =
  "b2b55434865a668decb494110d7fd970eed3ecc8837be2872f672ccbb95df974";
const model = "qwen3.5:4b-q4_K_M";
const endpoint = "http://127.0.0.1:11434";
const action = process.argv[2] ?? "status";
const managed = join(homedir(), ".local/share/local-assistant/ollama", version);
let binary =
  process.env.OLLAMA_BIN ||
  (existsSync(join(managed, "ollama")) ? join(managed, "ollama") : "ollama");
const env = {
  ...process.env,
  OLLAMA_HOST: "127.0.0.1:11434",
  OLLAMA_NO_CLOUD: "1",
  OLLAMA_CONTEXT_LENGTH: "4096",
  OLLAMA_NUM_PARALLEL: "1",
  OLLAMA_MAX_LOADED_MODELS: "1",
  OLLAMA_KEEP_ALIVE: "-1",
};
const alive = async () => {
  try {
    const r = await fetch(`${endpoint}/api/version`, {
      signal: AbortSignal.timeout(2000),
    });
    return r.ok;
  } catch {
    return false;
  }
};

if (action === "setup") {
  if (spawnSync(binary, ["--version"], { env, stdio: "ignore" }).error) {
    if (process.platform !== "darwin")
      throw new Error(
        "Install Ollama from https://ollama.com/download, then rerun pnpm models:setup.",
      );
    mkdirSync(managed, { recursive: true });
    const archive = join(managed, "ollama-darwin.tgz");
    if (!existsSync(archive)) {
      console.log(`Downloading official Ollama ${version}…`);
      const r = await fetch(
        `https://github.com/ollama/ollama/releases/download/v${version}/ollama-darwin.tgz`,
      );
      if (!r.ok) throw new Error(`Ollama download HTTP ${r.status}`);
      writeFileSync(archive, Buffer.from(await r.arrayBuffer()));
    }
    if (
      createHash("sha256").update(readFileSync(archive)).digest("hex") !==
      digest
    )
      throw new Error("Ollama archive checksum mismatch.");
    const result = spawnSync("tar", ["-xzf", archive, "-C", managed], {
      stdio: "inherit",
    });
    if (result.status !== 0) throw new Error("Ollama extraction failed.");
    binary = join(managed, "ollama");
  }
  if (process.platform === "darwin" && binary === join(managed, "ollama")) {
    const bin = join(homedir(), ".local/bin");
    mkdirSync(bin, { recursive: true });
    const link = join(bin, "ollama");
    if (!existsSync(link) && !lstatSync(link, { throwIfNoEntry: false }))
      symlinkSync(binary, link);
  }
  let child;
  try {
    if (!(await alive())) {
      child = spawn(binary, ["serve"], { env, stdio: "ignore" });
      let failure;
      child.on("error", (e) => {
        failure = e;
      });
      for (let i = 0; i < 30 && !(await alive()); i++) {
        if (failure) throw failure;
        await new Promise((r) => setTimeout(r, 200));
      }
      if (!(await alive())) throw new Error("Ollama did not start.");
    }
    console.log(`Installing ${model}; model weights stay in ~/.ollama/models.`);
    const response = await fetch(`${endpoint}/api/pull`, {
      method: "POST",
      body: JSON.stringify({ model, stream: true }),
      headers: { "Content-Type": "application/json" },
    });
    if (!response.ok) throw new Error(`Model download HTTP ${response.status}`);
    let buffer = "",
      last = "";
    for await (const chunk of response.body) {
      buffer += Buffer.from(chunk).toString();
      let newline;
      while ((newline = buffer.indexOf("\n")) >= 0) {
        const value = JSON.parse(buffer.slice(0, newline));
        buffer = buffer.slice(newline + 1);
        if (value.error) throw new Error(value.error);
        const status = value.total
          ? `${value.status}: ${Math.floor(((value.completed || 0) / value.total) * 10) * 10}%`
          : value.status;
        if (status !== last) {
          console.log(status);
          last = status;
        }
      }
    }
    const tags = await (await fetch(`${endpoint}/api/tags`)).json();
    const installed = tags.models.find((m) => m.name === model);
    if (!installed)
      throw new Error("Download ended without an installed model.");
    console.log(
      JSON.stringify(
        {
          model,
          digest: installed.digest,
          size: installed.size,
          details: installed.details,
        },
        null,
        2,
      ),
    );
    console.log("Ready. Local Assistant starts Ollama when needed.");
  } finally {
    child?.kill();
  }
} else if (action === "start") {
  if (await alive()) console.log(`Ollama is already running at ${endpoint}.`);
  else {
    const child = spawn(binary, ["serve"], { env, stdio: "inherit" });
    child.on("error", (e) => {
      console.error(e.message);
      process.exitCode = 1;
    });
    for (const signal of ["SIGINT", "SIGTERM"])
      process.on(signal, () => child.kill(signal));
    child.on("exit", (code) => {
      process.exitCode = code ?? 0;
    });
  }
} else if (action === "status") {
  if (!(await alive()))
    throw new Error(
      "Ollama is stopped. Run pnpm models:start, or Check connection in the app.",
    );
  for (const path of ["version", "tags", "ps"])
    console.log(
      path,
      JSON.stringify(await (await fetch(`${endpoint}/api/${path}`)).json()),
    );
} else throw new Error("Use setup, start, or status.");
