import { existsSync, readFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

export function localSigningIdentity(env = process.env) {
  if (env.LOCAL_ASSISTANT_SIGNING_IDENTITY)
    return env.LOCAL_ASSISTANT_SIGNING_IDENTITY;
  const file = join(homedir(), ".local/share/local-assistant/signing.json");
  if (!existsSync(file)) return "-";
  const value = JSON.parse(readFileSync(file, "utf8"));
  if (!/^[A-Fa-f0-9]{40}$/.test(value.identity))
    throw new Error(
      "Invalid local signing identity. Check local-assistant/signing.json.",
    );
  return value.identity;
}
