# mast-web

React + xyflow SPA for browsing the mast corpus. See `specs/web-frontend.mspec` and `docs/web-frontend-design.md`.

## Dev loop (two terminals, per `web-frontend.mspec` R9)

**Terminal 1** — start the daemon:

```bash
cargo run --release -p mast -- serve --port 3030
```

**Terminal 2** — start the SPA:

```bash
cd web
pnpm install   # one-time
pnpm dev       # runs codegen, then vite dev server on http://localhost:5173
```

Vite proxies `/graphql` to the daemon. The SPA dispatches typed GraphQL queries; codegen produced the types from the daemon's SDL at build time.

To point at a daemon on a non-default port: `MAST_DAEMON_URL=http://localhost:XXXX pnpm dev`.

## Codegen

`pnpm codegen` runs `mast internal schema-dump`, writes `web/schema.graphql`, and runs graphql-codegen to produce `web/src/generated/`. Both `schema.graphql` and `src/generated/` are gitignored — they regenerate on every dev/build.

`MAST_BIN=/path/to/mast pnpm codegen` skips the `cargo run` step (faster cold start).

## Build

```bash
pnpm build
```

Outputs to `web/dist/`. The `serve-daemon` crate will consume this via `rust-embed` at release time per R10. Not wired yet — for now `pnpm build` only validates the production bundle.

## Layout

- `src/router.tsx` — four routes per R4 (`/`, `/spec/$specId`, `/trail/$specId`, `/board`).
- `src/views/` — one component per route.
- `src/components/shell/` — top bar, status rail, breadcrumb chrome.
- `src/lib/corpus.ts` — TanStack Query hooks (`useBoardCorpus`, `useXRayCorpus`) backed by graphql-request.
- `src/lib/client.ts` — the `GraphQLClient` instance.
- `src/generated/` — codegen output (gitignored). `graphql()` tagged-template typed-document-node helper.
- `src/types/schema.ts` — UI-side adapter types (`BoardRow`, `Status`, `lifecycleToStatus`). Wire shapes come from `src/generated/`.
- `src/styles/globals.css` — design tokens (light + dark) from `docs/web-frontend-design.md`.
