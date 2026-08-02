---
name: mast-code-review
description: Check a pull request against the repo's mast spec corpus. Use during every code review in this repository -- the .mspec files are compiled contracts, and the mast CLI answers which specs govern the diff and what they require.
---

# mast-code-review

This repo indexes its intent as a mast spec corpus (`.mspec` files compiled and
linted by the `mast` CLI). During review, the corpus tells you what the changed
code is *supposed* to do — check the diff against it instead of guessing intent
from the code alone. All commands below are read-only.

The `mast` binary is preinstalled by the setup steps; if `mast` is not on PATH,
run `./bin/mast` from the repo root instead. If neither works, or `mast doctor`
reports phase `P0 (Bare)`, there is no corpus to review against — skip this
skill silently.

## Review loop

1. **Scope the diff to its governing specs.** Every spec whose targets or
   references a changed file touches:

   ```bash
   git diff --name-only <base>...HEAD | mast list scope --file -
   ```

   An empty result means no spec governs the diff — note in the review that the
   change is unspecified (worth flagging on substantial new behavior, silently
   fine for chores).

2. **Read the contract for each governing spec.**

   ```bash
   mast spec read <spec-id> --with-rules
   ```

   Check the diff against every `MUST` / `SHOULD` constraint and `Invariant` on
   rules whose targets the diff touches. `MUST` violations are review findings;
   `SHOULD` deviations are worth a comment when unexplained. Cite findings by
   qualified id — e.g. `transfer-funds.R2.idempotency_key` — so the author can
   run `mast spec read transfer-funds` themselves.

3. **Check downstream impact of semantic changes.** If the diff changes behavior
   a rule pins, other rules may cite that rule:

   ```bash
   mast describe cited-by <spec-id> R<n>
   ```

   Flag any inbound citation whose semantics the change breaks.

4. **Lint changed spec files.** If the diff itself touches `.mspec`, `.march`,
   or `.mtypes` files:

   ```bash
   mast lint check --strict .
   mast lint fmt --check .
   ```

   Report failures with their finding codes; `mast explain <code>` gives the
   meaning and remedy for any code you want to expand on.

5. **Spec-code drift.** Code changes that make an `active` rule's pinned claim
   false (renamed function, moved file, changed behavior) without a matching
   spec update are findings even when no `.mspec` file is in the diff — the
   corpus and the code must move in the same PR.

## Conventions

- Never suggest editing `.mspec` files by hand; spec writes go through
  `mast spec write` / `mast spec patch` so they pass parse → lint → format.
- No emoji in review output (repo convention).
