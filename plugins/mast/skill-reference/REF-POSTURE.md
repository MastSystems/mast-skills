# REF-POSTURE

> Shared reference section. The descriptive-not-prescriptive posture, cited via
> `Reference:`. **First-class single home** for fragment A8 — and the canonical home
> for the A14 *posture sources* (the double-home resolution routes A14.5 here, not
> to a REF-THEORY sub-pin, so the six named sources live in exactly one place).
> Cited by `orient` (Mode-E router), `mine` ("characterization-not-specification"),
> and `spec`.

## REF-POSTURE.descriptive

Mast is deployed into arbitrary codebases. Some are well-factored; some are not. The
skill prose must work in both cases without editorializing. The canonical move comes
from the pattern-language and legacy-code traditions:

- **Christopher Alexander, `The Timeless Way of Building` (1979)**: "The patterns
  are not invented ... they are *discovered*." Patterns describe forces already at
  play in successful buildings; they are not rules imposed by the architect. In mast
  prose: replace "the architecture is X" with "we observed X recurring in this
  corpus."
- **Alistair Cockburn, "Hexagonal Architecture" (2005)**: "I did not invent this ...
  I just noticed people doing it and gave it a name." When documenting a repo's
  layering, *name what's there* rather than legislate.
- **Michael Feathers, `Working Effectively with Legacy Code` (2004), ch. 13 --
  characterization tests**: "A test that characterizes the actual behavior of a
  piece of code. We aren't writing it to specify what the code should do, but to
  *find out what it actually does*." First-contact with any onboarded codebase is
  characterization, not specification. The mining skill's first pass produces
  *findings*, not *prescriptions*.
- **Peter Naur, "Programming as Theory Building" (1985)**: "The death of a program
  happens when the programmer team ... is dissolved. The theory built by that team
  has been lost." Treat existing idiosyncrasies as residue of theory we don't yet
  share, not as defects. Phrase findings as "this repo treats X as Y" rather than "X
  should be Y."
- **Rich Hickey, "Simple Made Easy" (Strange Loop, 2011)**: "Simple is an objective
  notion. Easy is relative." Don't disguise "we haven't read it yet" as "this code
  is complex." Separate honest complexity reports from unfamiliarity.
- **Argyris & Schon, `Theory in Practice` (1974) -- theory-in-use vs espoused
  theory**: what practitioners *say* they do versus what their artifacts reveal. The
  mining skill must surface both and flag the divergence; assuming the README is
  accurate is a category error.

**The smell pressure-valve.** Fowler, `Refactoring` (1999, ch. 3): "A smell is
something that's quick to spot ... no set of metrics rivals informed human
intuition." Calling something a *smell* preserves the right to flag without
legislating: it says "look here," not "fix this now." Mast's bleed taxonomy is
written in this idiom -- every entry is a *symptom*, not a *violation*.

**The line not to cross.** Pure description of chaos becomes useless. Larsen & Derby
(`Agile Retrospectives`, 2006) call this "data without theme" -- readers drown. Beck
(`Smalltalk Best Practice Patterns`, 1997): "If you simply imitate what you see, you
will imitate the mistakes along with the successes." So: when describing a hairy
convention, the prose answers two questions explicitly -- *what does the corpus do
here* (theory-in-use) and *which existing spec or `AGENTS.md` sentence would tell us
whether this is intentional* (espoused theory). If neither can be answered, mark it a
smell and move on; do not paper over the gap with confident-sounding architecture
claims.

## REF-POSTURE.current-state

**Specs mirror the current state of the codebase — always.** A reader (human or
agent) opens the corpus to load *what the system is and does now*, so it can make
the next change; every sentence that instead narrates how the system got that way —
superseded decisions, abandoned approaches, "we used to..." — taxes that reader
without informing the change. Parnas's framing (see
**REF-THEORY.spec-theory-pointer**) is the one-line test: a spec is the idealized
post-hoc contract, not the discovery history.

This is not a ban on history — it is a routing rule. Time has typed homes, and each
carries exactly one token of it:

- **Git** answers "when did this change, in which commit, by whom." Spec prose never
  restates it; a point-in-time read of the corpus is a checkout, not a paragraph.
- **Lifecycle chips** (`[amended]`, `[retired]`) are the only in-spec history
  marker: one word of state, no narrative. A `[retired]` rule keeps its ID so
  inbound citations still resolve; its body is not a story about why it retired.
- **ADRs** (`docs/adrs/`) hold why a decision was made. Rationale is immutable,
  rules are amendable, and the `rationale-keys` lint enforces the split.
- **`open:` markers** hold present-tense uncertainty — "unconfirmed today," never
  "disputed back then."

The corollary for stale or dead code: staleness is described **as a current fact**
("`X` is unused; no call site remains"), tagged `[smell]`, and left there — do not
reconstruct the path that stranded it. If a sentence tells the reader something the
current tree and graph cannot, it belongs in a rule; if it only tells them where
the tree came from, it belongs in git, a chip, or an ADR — never in spec prose.
