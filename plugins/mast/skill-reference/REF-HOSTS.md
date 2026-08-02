# REF-HOSTS

> Shared reference section. Single home for the agent-host doctrine: which agent
> hosts a repo has opted into, where that choice is persisted (`.mast-hosts`),
> what repo-level wiring each host requires, and the host-wiring probe that
> `start` runs during onboarding and `check` runs during verification. Cited via
> `Reference:`. The bundled wiring templates live in the plugin at
> `templates/github/`.

## The host registry (H1)

A repo opts into one or more **agent hosts** — the runtimes that agents use to
work on the repo. The registry has two ids (machine-coupled; the probe and the
`.mast-hosts` file both match on them — `preserve-verbatim`):

| Host id | Surface | Repo-level wiring |
|---------|---------|-------------------|
| `claude-code` | Claude Code (CLI, desktop, web) via the mast plugin | None required. The plugin ships skills, hooks, and the binary shim. Recommended: the AGENTS.md sentinel zone (`mast context onboard` + `render`). |
| `github-copilot` | GitHub Copilot: the CLI plugin, **Copilot code review** (the default PR reviewer), and the **Copilot coding agent** | The GitHub wiring set (H3) — the code-review and coding-agent surfaces run in their own ephemeral environments and only see what is committed to the repo. |

A repo may list both. An empty or absent `.mast-hosts` means the choice has not
been made yet — the `start` skill asks during onboarding (it is an onboarding
question, not an error).

## The `.mast-hosts` file (H2)

The choice persists in **`.mast-hosts`** at the repo root, next to `mast.toml`.
Format: one host id per line, `#` starts a comment, blank lines ignored:

```
# Agent hosts wired for this repo — managed by /mast:start (REF-HOSTS).
claude-code
github-copilot
```

Read it in POSIX shell (this is the canonical parse — workflows use it too):

```bash
sed -e 's/#.*$//' -e 's/[[:space:]]*$//' -e '/^$/d' .mast-hosts 2>/dev/null
```

**Why not `mast.toml`.** The binary validates `mast.toml` strictly and rejects
unknown top-level keys (allowed today: `specs_dir`, `schema_file`, `docs_dir`,
`loop`, `line_width`) — an `[agents]` table there is a `doctor` **blocker** that
takes the whole corpus down to `P0 (Bare)`. So host choice lives in a sibling
dotfile the binary ignores, following the existing root-dotfile convention
(`.mast-version`, `.mastignore`). If a future binary release adds a first-class
`[agents]` table to `mast.toml`, migrate the file's contents there and retire
`.mast-hosts`; until then, never write host config into `mast.toml`.

## The GitHub wiring set (H3)

When `github-copilot` is listed, four artifacts make the GitHub-side pipeline
work. Copilot code review and the Copilot coding agent each run in an ephemeral
GitHub Actions-powered environment, so the binary must be provisioned *inside
that environment, from the repo itself* — the interactive plugin install does
not exist there.

1. **Vendored shim: `bin/mast` + `.mast-version`.** Copy both from the plugin
   (`bin/mast` and `.mast-version` under the plugin root) to the repo root. The
   shim resolves its pin from `.mast-version` next to its parent directory, so
   the vendored pair is self-contained: `./bin/mast <args>` fetches the pinned
   release, SHA-256-verifies it, caches it, and execs. This is the same
   "repo that vendors the shim" mode REF-BINARY documents.
2. **`.github/workflows/copilot-setup-steps.yml`.** Preinstalls tooling in the
   agent environment: warms the shim once and links `mast` onto `PATH`. The
   Copilot coding agent reads this file directly; **Copilot code review falls
   back to it** when no `.github/workflows/copilot-code-review.yml` exists —
   ship the shared file unless the repo needs review-specific setup.
3. **`.github/skills/mast-code-review/SKILL.md`.** The agent skill Copilot code
   review loads to explore the spec corpus during a review: scope the diff to
   governing specs, read the contracts, flag violations by rule id. Review-time
   tool calls are read-only, which matches mast's query surface exactly.
4. **`.github/copilot-instructions.md`.** Baseline instructions for every
   Copilot surface: the corpus exists, specs are contracts, drive everything
   through the `mast` CLI. Append the mast section if the file already exists —
   never overwrite user content.

**Firewall caveat.** The Copilot environments enable a firewall by default. The
shim downloads from `github.com/MastSystems/mast-skills/releases/...`, which
redirects to `objects.githubusercontent.com` / `release-assets.githubusercontent.com`
— if the first setup-steps run fails on the download, those hosts need
allowlisting under repository settings → Copilot → Internet access.

## Installing the wiring (H4)

The templates ship in the plugin under `templates/github/`:

```
templates/github/copilot-setup-steps.yml         -> .github/workflows/copilot-setup-steps.yml
templates/github/skills/mast-code-review/SKILL.md -> .github/skills/mast-code-review/SKILL.md
templates/github/copilot-instructions.md          -> .github/copilot-instructions.md  (append if exists)
```

Resolve the plugin root as `${CLAUDE_PLUGIN_ROOT}` when set; otherwise locate it
relative to the skill file you are executing (skills live at
`<plugin-root>/skills/<name>/SKILL.md`). Copy, do not symlink. Vendor the shim
pair (H3 item 1) in the same step. Then write `.mast-hosts` and commit all of it
— wiring that is not committed does not exist as far as the Copilot environments
are concerned.

## The host-wiring probe (H5)

`mast doctor` is the authoritative corpus probe but knows nothing about host
wiring (it is a binary concern only once `mast.toml` grows an `[agents]` table).
The probe below is the plugin-layer supplement: run it **after** `mast doctor`
and merge its findings into the same report, in doctor's finding style.

```bash
HOSTS=$(sed -e 's/#.*$//' -e 's/[[:space:]]*$//' -e '/^$/d' .mast-hosts 2>/dev/null)
# No .mast-hosts at all -> onboarding gap, not an error:
#   info: no .mast-hosts found; agent hosts not chosen -- /mast:start wires them
case "$HOSTS" in *github-copilot*)
    test -x bin/mast                                      || echo "MISSING bin/mast"
    test -f .mast-version                                 || echo "MISSING .mast-version"
    test -f .github/workflows/copilot-setup-steps.yml \
      -o -f .github/workflows/copilot-code-review.yml     || echo "MISSING copilot-setup-steps.yml"
    test -f .github/skills/mast-code-review/SKILL.md      || echo "MISSING mast-code-review skill"
    test -f .github/copilot-instructions.md               || echo "MISSING copilot-instructions.md"
;; esac
```

Report each `MISSING` line as a doctor-style finding, e.g.:

```
warning: host github-copilot is declared in .mast-hosts but .github/workflows/copilot-setup-steps.yml is missing
         -- Copilot code review and the coding agent cannot provision mast; re-run /mast:start to install the wiring
```

Severity doctrine: a declared host with missing wiring is a **warning** (the
corpus itself is healthy; the host is under-wired) — it never blocks a push. No
`.mast-hosts` is an **info**. For `claude-code` there is nothing to probe beyond
what `mast doctor` already covers (it flags a non-mast-aware AGENTS.md itself).
