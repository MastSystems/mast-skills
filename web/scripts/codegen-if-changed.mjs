// Run graphql-codegen only when its inputs have changed.
//
// graphql-codegen re-parses the schema and rescans every document on each
// invocation, even when nothing changed -- a few wasted seconds on every
// `pnpm dev` / `build` / `typecheck`. This guard hashes the codegen inputs
// (config + schema + all non-generated source) and skips the run when the
// hash matches the last successful run and the generated output is present.
//
// Correctness: the hash covers every `.ts`/`.tsx` under `src/` except the
// generated `src/gql/` tree, so any query/fragment edit forces a regen.
// On a fresh checkout the cache file is absent, so codegen always runs once.

import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const webDir = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const srcDir = join(webDir, "src");
// Mirror codegen.ts: output defaults to ./src/generated/ and is overridable
// via MAST_CODEGEN_OUT. This tree is codegen's own output, so it must be
// excluded from the input hash (otherwise every run changes the hash and the
// cache never hits) and its presence is the "output already built" signal.
const generatedDir = resolve(webDir, process.env.MAST_CODEGEN_OUT ?? "src/generated");
const cacheFile = join(webDir, "node_modules", ".cache", "mast-codegen.hash");

/** Recursively collect source files that feed codegen, skipping generated output. */
function collectSources(dir, acc) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name);
    if (full === generatedDir) continue; // never hash codegen's own output
    if (entry.isDirectory()) {
      collectSources(full, acc);
    } else if (/\.(ts|tsx)$/.test(entry.name)) {
      acc.push(full);
    }
  }
  return acc;
}

function computeHash() {
  const hash = createHash("sha256");
  const inputs = [
    join(webDir, "codegen.ts"),
    resolve(webDir, "..", "schema.graphql"),
    ...collectSources(srcDir, []).sort(),
  ];
  for (const file of inputs) {
    if (!existsSync(file)) continue;
    hash.update(file);
    hash.update(readFileSync(file));
  }
  return hash.digest("hex");
}

const current = computeHash();
const outputPresent =
  existsSync(generatedDir) && statSync(generatedDir).isDirectory();
const cached = existsSync(cacheFile)
  ? readFileSync(cacheFile, "utf8").trim()
  : null;

if (cached === current && outputPresent) {
  console.log("codegen: inputs unchanged, skipping");
  process.exit(0);
}

const result = spawnSync(
  "graphql-codegen",
  ["--config", "codegen.ts"],
  { cwd: webDir, stdio: "inherit", shell: process.platform === "win32" },
);
if (result.status !== 0) process.exit(result.status ?? 1);

mkdirSync(dirname(cacheFile), { recursive: true });
// `current` already excludes the generated tree, so it is stable across the
// run and is the correct key for the next invocation.
writeFileSync(cacheFile, current);
