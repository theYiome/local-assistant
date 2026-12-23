import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { desktopArguments } from "./desktop-args.mjs";
const config = (name) =>
  JSON.parse(
    readFileSync(
      new URL(`../apps/desktop/src-tauri/${name}`, import.meta.url),
      "utf8",
    ),
  );
test("development and debug bundles have a separate permission identity", () => {
  const release = config("tauri.conf.json"),
    development = config("tauri.dev.conf.json");
  assert.notEqual(development.identifier, release.identifier);
  assert.notEqual(development.productName, release.productName);
  assert.equal(development.productName, "Local Assistant Dev");
  for (const [action, extra] of [
    ["dev", []],
    ["build", ["--bundles", "app", "--debug"]],
  ]) {
    const args = desktopArguments(action, extra);
    assert.equal(
      args[args.indexOf("--config") + 1],
      "src-tauri/tauri.dev.conf.json",
    );
  }
});
test("release builds keep the existing identity and arguments", () => {
  assert.equal(
    config("tauri.conf.json").identifier,
    "com.yiome.local-assistant",
  );
  assert.deepEqual(desktopArguments("build", ["--bundles", "app"]), [
    "--filter",
    "@local-assistant/desktop",
    "tauri",
    "build",
    "--bundles",
    "app",
  ]);
});
test("shared packaging does not require Mac resources on other platforms", () => {
  const shared=config("tauri.conf.json"), mac=config("tauri.macos.conf.json");
  assert.equal(shared.bundle.resources,undefined);
  assert.equal(shared.bundle.targets,undefined);
  assert.deepEqual(mac.bundle.targets,["app"]);
  assert.equal(mac.bundle.resources["../../../native/macos/bin/"],"native/");
});
