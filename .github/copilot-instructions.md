# Copilot instructions for mast-skills

This is the distribution repo for the mast plugin: skills, hooks, subagents,
and the binary shim under `plugins/mast/`, plus worked-example spec corpora
under `examples/`. The `.mspec` files are compiled contracts, not prose — they
are parsed, linted, and canonically formatted by the `mast` CLI.

- The binary is provisioned by the Copilot setup steps; fall back to
  `./bin/mast` if `mast` is not on PATH.
- Query the example corpora instead of re-reading them:
  `mast -C examples/ledger describe stats`, `mast -C examples/ledger spec read
  <id> --with-rules`.
- Never edit `.mspec` files as raw text; write through `mast spec write` /
  `mast spec patch` so changes pass parse → lint → format.
- Skills under `plugins/mast/skills/` cite shared doctrine from
  `plugins/mast/skill-reference/REF-*.md`; keep citations and
  `preserve-verbatim` literals intact.
- No emoji in any output, spec content, or commit message (repo convention).
- Gate spec changes with `mast -C examples/<name> lint check .` before
  finishing.
