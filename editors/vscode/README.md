# mast VS Code extension

Syntax highlighting and Language Server Protocol support for `.mspec`, `.march`, and `.mtypes` files.

## Features

- **Syntax highlighting** for the three mast file kinds via a shared TextMate grammar (`source.mast`). Block keywords (`References`, `Targets`, `Depends on`, `Define`, `Boundary`, `Invariants`, `Edges`, `EdgeTypes`), rule headers (`Rule R<n> [status]`), `Given`/`When`/`Then`/`Cites` clauses, normative prefixes (`MUST`/`SHOULD`/`MAY`), `component`/`edge`/`edge-type` declarations, `-[kind]->` arrows, `$anchors`, `{placeholders}`, and `@file=` refs are all themed.
- **LSP integration** with `mast-lsp`. Diagnostics from `mast lint check` flow into VS Code on every edit, and code actions surface the `Result.fix` payload for one-click application.

## Requirements

- The `mast` CLI must be installed and reachable. The extension defaults to `mast` on `PATH`; override with the `mast.path` setting to point at a specific binary (e.g. `./bin/mast` to use the repo's pinned shim).

## Settings

| Setting | Default | Description |
| --- | --- | --- |
| `mast.path` | `"mast"` | Path to the `mast` executable. Absolute paths are honored as-is; relative paths resolve against the workspace root. |
| `mast.trace.server` | `"off"` | LSP trace verbosity (`off` / `messages` / `verbose`). |

## Development

```sh
cd editors/vscode
npm install
npm run compile
# Then "Run Extension" from the VS Code Debug panel.
```

The grammar lives in `syntaxes/mast.tmLanguage.json`; the LSP client in `client/extension.ts`. The server itself is the `mast-lsp` crate at the repo root (`lsp/`).
