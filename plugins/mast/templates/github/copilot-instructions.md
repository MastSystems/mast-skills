<!-- mast section (installed by /mast:start -- REF-HOSTS). If this repo already
     has a copilot-instructions.md, append this section instead of overwriting. -->

## mast spec corpus

This repository indexes its intent as a mast spec corpus: `.mspec` files are
compiled contracts (with `.march` architecture and `.mtypes` vocabulary files),
validated by the `mast` CLI. The binary is provisioned by the Copilot setup
steps; fall back to `./bin/mast` if `mast` is not on PATH.

- Start any task by querying, not re-reading: `mast describe stats` for corpus
  shape, `git diff --name-only | mast list scope --file -` for the specs
  governing the current change, `mast spec read <id> --with-rules` for the full
  contract.
- Specs are the source of truth for intended behavior. Code changes that
  contradict an `active` rule must update the spec in the same PR.
- Never edit `.mspec` files as raw text; write through `mast spec write` /
  `mast spec patch` so every change passes parse → lint → canonical format.
- Before finishing, run `mast lint check .` (CI runs the same gate).
