---
name: mast-code-review
description: Check a pull request against the mast spec corpora in this repository. Use during every code review here -- the .mspec files under examples/ are compiled contracts validated by the mast CLI, and the skills under plugins/mast/ are the product being reviewed.
---

# mast-code-review

This is the mast plugin distribution repo. The spec corpora live in the worked
examples — `examples/ledger` (full corpus: specs, architecture, governance) and
`examples/grammar-tour` — and the plugin itself lives under `plugins/mast/`. The
`mast` binary is preinstalled by the setup steps (fall back to `./bin/mast`).
All commands below are read-only.

## Review loop

1. **Diff touches an example corpus** (`examples/*/specs/` or `examples/*/src/`):
   scope the change to its governing specs and check it against their contracts:

   ```bash
   git diff --name-only <base>...HEAD | sed -n 's#^examples/ledger/##p' | mast -C examples/ledger list scope --file -
   mast -C examples/ledger spec read <spec-id> --with-rules
   ```

   `MUST` violations in changed code are review findings; cite them by
   qualified id (e.g. `transfer-funds.R2.idempotency_key`). Spec files changed
   in the diff must pass `mast -C examples/<name> lint check --strict .` and
   `mast -C examples/<name> lint fmt --check .` — report failures by finding
   code (`mast explain <code>` expands any of them). Code changes that make an
   `active` rule's pinned claim false without a matching spec update in the
   same PR are findings even when no spec file is in the diff.

2. **Diff touches the plugin** (`plugins/mast/`): check the repo's structural
   invariants — skills cite reference sections via their `Reference:` line and
   the cited `REF-*.md` files exist in `plugins/mast/skill-reference/`;
   machine-coupled literals marked `preserve-verbatim` are not paraphrased;
   `.claude-plugin/` and `.copilot-plugin/` manifests stay in lockstep; no
   emoji anywhere (repo convention). Wiring templates under
   `plugins/mast/templates/github/` must stay consistent with the doctrine in
   `plugins/mast/skill-reference/REF-HOSTS.md` and with this repo's own
   `.github/` wiring.

3. **Never suggest hand-editing `.mspec` files** — spec writes go through
   `mast spec write` / `mast spec patch` (parse → lint → format).
