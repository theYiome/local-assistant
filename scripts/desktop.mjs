import { spawnSync } from "node:child_process";
import { homedir } from "node:os";
import { delimiter, join } from "node:path";
import { desktopArguments } from "./desktop-args.mjs";
import { localSigningIdentity } from "./local-signing.mjs";
const action = process.argv[2] ?? "dev";
const env = {
  ...process.env,
  PATH: `${join(homedir(), ".cargo", "bin")}${delimiter}${process.env.PATH ?? ""}`,
};
const command = process.platform === "win32" ? "pnpm.cmd" : "pnpm";
const args =
  action === "test" ? null : desktopArguments(action, process.argv.slice(3));
if (args && process.platform === "darwin") {
  const identity = localSigningIdentity();
  env.LOCAL_ASSISTANT_SIGNING_IDENTITY = identity;
  args.push(
    "--config",
    JSON.stringify({ bundle: { macOS: { signingIdentity: identity } } }),
  );
  console.log(
    identity === "-"
      ? "Ad-hoc signing: run pnpm signing:setup to keep a stable local identity."
      : "Using persistent local signing identity.",
  );
}
const run = (cmd, argv) =>
  spawnSync(cmd, argv, {
    stdio: "inherit",
    env,
    shell: process.platform === "win32",
  }).status ?? 1;
if (args) process.exit(run(command, args));
const launcher = run(process.execPath, [
  "--test",
  "scripts/desktop-args.test.mjs",
]);
const core = launcher || run("cargo", ["test", "--workspace"]);
process.exit(
  core || run(command, ["--filter", "@local-assistant/desktop", "typecheck"]),
);
