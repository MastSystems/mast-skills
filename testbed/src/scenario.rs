//! Deterministic host synthesis (R2 `host-synthesis`).
//!
//! A [`Scenario`] is a **pure function of the scenario seed**: the seed fixes
//! every degree of freedom — host language flavor, file and directory names,
//! nesting, identifier names, and the extra edge-type vocabulary — so two
//! runs with the same seed produce byte-identical staged trees (invariant
//! I2 `deterministic`). The host project is generated content, never a copy
//! of or a path into the mast-spec repository (R2 `foreign_repo`).
//!
//! Everything here is data: the scenario describes *what* each phase stages
//! as `(relative path, content)` pairs; the engine owns the filesystem writes
//! (through the shared testutil helpers, R5 `shared_helpers`) and the
//! subprocess probes.

use serde::{Deserialize, Serialize};

use crate::expectation_matrix::{CountKind, OutputSpec};
use crate::probe::Subjects;
use crate::Phase;

/// One file the scenario stages: a root-relative path plus its full content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StagedFile {
    /// Root-relative path (never absolute, never containing `..` — invariant
    /// I1 `sandboxed`).
    pub path: String,
    pub content: String,
}

/// Host project language flavor — one of the seed's freedom axes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostFlavor {
    TypeScript,
    Python,
    Go,
}

/// `splitmix64` — a tiny, dependency-free, deterministic PRNG. This is the
/// only "randomness" in the crate and it is a pure function of the seed.
struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }

    fn pick<'a, T>(&mut self, options: &'a [T]) -> &'a T {
        &options[(self.next() % options.len() as u64) as usize]
    }
}

const DOMAINS: [(&str, &str); 6] = [
    ("linkhub", "link"),
    ("shopcart", "order"),
    ("taskflow", "task"),
    ("notewell", "note"),
    ("photofeed", "photo"),
    ("chatrelay", "message"),
];
const VERBS_CREATE: [&str; 3] = ["create", "register", "submit"];
const VERBS_RESOLVE: [&str; 3] = ["resolve", "lookup", "fetch"];
const TERMS: [&str; 4] = ["short_code", "record_key", "entry_tag", "trace_slug"];
const CONSTITUTIONS: [&str; 3] = ["host-governance", "project-constitution", "eng-baseline"];
const FLAVORS: [HostFlavor; 3] = [HostFlavor::TypeScript, HostFlavor::Python, HostFlavor::Go];

/// Extra edge types beyond the always-present `Calls` + `Reads`:
/// `(name, transport, description)`. The seed picks how many and from where
/// the rotation starts.
const EXTRA_EDGE_TYPES: [(&str, &str, &str); 3] = [
    (
        "Queues",
        "amqp",
        "a component publishes work onto a queue consumed by another component",
    ),
    (
        "Streams",
        "kafka",
        "a component consumes an ordered event stream produced by another component",
    ),
    (
        "Caches",
        "in-process",
        "a component memoizes results owned by another component",
    ),
];

/// A fully determined synthesis plan for one host project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scenario {
    pub seed: u64,
    pub flavor: HostFlavor,
    /// Domain id — also the `.march` file stem and the host package name.
    pub domain: String,
    /// The host's business noun; spec ids and ports derive from it.
    pub noun: String,
    pub verb_create: String,
    pub verb_resolve: String,
    /// The first feature spec's `Define` term.
    pub term: String,
    /// Constitution spec id (staged at P6).
    pub constitution: String,
    /// Extra edge types staged into the owned vocabulary at P3.
    pub extra_edge_types: Vec<(String, String, String)>,
    /// Seed bit: stage one extra nested utility source file.
    pub deep_nest: bool,
}

impl Scenario {
    /// Pure synthesis plan from the seed (R2 `invariant.deterministic`).
    pub fn from_seed(seed: u64) -> Scenario {
        let mut rng = SplitMix64(seed);
        let (domain, noun) = *rng.pick(&DOMAINS);
        let flavor = *rng.pick(&FLAVORS);
        let verb_create = rng.pick(&VERBS_CREATE).to_string();
        let verb_resolve = rng.pick(&VERBS_RESOLVE).to_string();
        let term = rng.pick(&TERMS).to_string();
        let constitution = rng.pick(&CONSTITUTIONS).to_string();
        let extra_count = 1 + (rng.next() % 3) as usize; // 1..=3
        let start = (rng.next() % 3) as usize;
        let mut extra_edge_types: Vec<(String, String, String)> = (0..extra_count)
            .map(|i| {
                let (n, t, d) = EXTRA_EDGE_TYPES[(start + i) % EXTRA_EDGE_TYPES.len()];
                (n.to_string(), t.to_string(), d.to_string())
            })
            .collect();
        extra_edge_types.sort();
        let deep_nest = rng.next().is_multiple_of(2);
        Scenario {
            seed,
            flavor,
            domain: domain.to_string(),
            noun: noun.to_string(),
            verb_create,
            verb_resolve,
            term,
            constitution,
            extra_edge_types,
            deep_nest,
        }
    }

    /// First feature spec id (staged at P4) — the `spec read` subject.
    pub fn spec1(&self) -> String {
        format!("{}-{}", self.noun, self.verb_create)
    }

    /// Cross-linking spec id (staged at P7) — the `graph` subject.
    pub fn spec2(&self) -> String {
        format!("{}-{}", self.noun, self.verb_resolve)
    }

    pub fn subjects(&self) -> Subjects {
        Subjects {
            read_spec: self.spec1(),
            graph_spec: self.spec2(),
        }
    }

    fn pascal_noun(&self) -> String {
        let mut chars = self.noun.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            None => String::new(),
        }
    }

    fn service(&self) -> String {
        format!("{}Service", self.pascal_noun())
    }

    fn controller(&self) -> String {
        format!("{}Controller", self.pascal_noun())
    }

    /// Fill scenario identifiers into a template. `%ROOT%` is deliberately
    /// left untouched — the engine normalizes observed output to `%ROOT%`
    /// instead of resolving expectations to an absolute path, so reports stay
    /// identical up to the temp-root prefix (invariant I2).
    pub fn render(&self, template: &str) -> String {
        template
            .replace("%DOMAIN%", &self.domain)
            .replace("%SPEC1%", &self.spec1())
            .replace("%SPEC2%", &self.spec2())
            .replace("%CONST%", &self.constitution)
            .replace("%SERVICE%", &self.service())
            .replace("%CONTROLLER%", &self.controller())
            .replace("%TERM%", &self.term)
            .replace("%NOUN%", &self.noun)
            .replace("%VC%", &self.verb_create)
            .replace("%VR%", &self.verb_resolve)
    }

    // ── staged content per phase ───────────────────────────────────────────

    fn host_files(&self) -> Vec<StagedFile> {
        let mut files = vec![StagedFile {
            path: "README.md".into(),
            content: self.render(
                "# %DOMAIN%\n\nA synthesized host project. Generated by mast-testbed; \
                 not a mast corpus.\n",
            ),
        }];
        match self.flavor {
            HostFlavor::TypeScript => {
                files.push(StagedFile {
                    path: "package.json".into(),
                    content: self.render(
                        "{\n  \"name\": \"%DOMAIN%\",\n  \"version\": \"0.1.0\",\n  \"private\": true\n}\n",
                    ),
                });
                files.push(StagedFile {
                    path: self.render("src/%NOUN%.ts"),
                    content: self.render(
                        "export function %VC%(input: string): string {\n  return input.trim();\n}\n",
                    ),
                });
                if self.deep_nest {
                    files.push(StagedFile {
                        path: "src/lib/util/format.ts".into(),
                        content: "export const pad = (s: string): string => s.padEnd(8);\n".into(),
                    });
                }
            }
            HostFlavor::Python => {
                files.push(StagedFile {
                    path: "pyproject.toml".into(),
                    content: self.render("[project]\nname = \"%DOMAIN%\"\nversion = \"0.1.0\"\n"),
                });
                files.push(StagedFile {
                    path: self.render("%DOMAIN%/__init__.py"),
                    content: String::new(),
                });
                files.push(StagedFile {
                    path: self.render("%DOMAIN%/%NOUN%.py"),
                    content: self.render("def %VC%(payload):\n    return payload\n"),
                });
                if self.deep_nest {
                    files.push(StagedFile {
                        path: self.render("%DOMAIN%/util/helpers.py"),
                        content: "def pad(s):\n    return s.ljust(8)\n".into(),
                    });
                }
            }
            HostFlavor::Go => {
                files.push(StagedFile {
                    path: "go.mod".into(),
                    content: self.render("module example.com/%DOMAIN%\n\ngo 1.22\n"),
                });
                files.push(StagedFile {
                    path: "main.go".into(),
                    content: "package main\n\nfunc main() {}\n".into(),
                });
                if self.deep_nest {
                    files.push(StagedFile {
                        path: self.render("internal/%NOUN%/%NOUN%.go"),
                        content: self
                            .render("package %NOUN%\n\nfunc Pad(s string) string { return s }\n"),
                    });
                }
            }
        }
        files
    }

    fn march_content(&self, with_compliance: bool) -> String {
        let compliance = if with_compliance {
            self.render("Compliance %CONST%\n  enforces: baseline\n  pending: R1\n\n")
        } else {
            String::new()
        };
        let body = self.render(
            "spec: %DOMAIN%\n\
             title: L6 architecture for the %DOMAIN% domain\n\
             status: pending\n\
             version: 1\n\
             roots: src/\n\
             \n\
             @COMPLIANCE@\
             service %SERVICE%\n\
             \x20 port: %VC%_%NOUN%\n\
             \x20 port: %VR%_%NOUN%\n\
             \x20 expose: %VR%_%NOUN%\n\
             \n\
             controller %CONTROLLER%\n\
             \x20 port: handle_request\n\
             \n\
             Edges\n\
             \x20 edge e1: %CONTROLLER% -[Calls]-> %SERVICE% note: synthesized host wiring, no in-tree call site\n",
        );
        body.replace("@COMPLIANCE@", &compliance)
    }

    fn vocabulary_content(&self) -> String {
        let mut edge_types: Vec<(String, String, String)> = vec![
            (
                "Calls".into(),
                "in-process".into(),
                "a component synchronously invokes an operation on another component".into(),
            ),
            (
                "Reads".into(),
                "in-process".into(),
                "a component reads data owned or produced by another component".into(),
            ),
        ];
        edge_types.extend(self.extra_edge_types.iter().cloned());
        edge_types.sort();
        let mut out = String::from(
            "spec: vocabulary\n\
             title: Project edge-type and component-type vocabulary\n\
             status: pending\n\
             version: 1\n\
             default-edge-type: Calls\n\
             \n\
             EdgeTypes\n",
        );
        for (name, transport, description) in &edge_types {
            out.push_str(&format!(
                "  edge-type {name}\n    transport: {transport}\n    direction: directed\n    description: {description}\n"
            ));
        }
        out.push_str(
            "\nComponentTypes\n\
             \x20 component-type service\n\
             \x20   description: encapsulates domain logic and exposes operations to consumers\n\
             \x20 component-type controller\n\
             \x20   description: handles inbound requests and delegates to domain services\n\
             \x20 component-type repository\n\
             \x20   description: manages persistence and data access for a bounded context\n",
        );
        out
    }

    fn spec1_content(&self, attached: bool) -> String {
        let uses = if attached {
            self.render("uses { component:%SERVICE% } from %DOMAIN%\n\n")
        } else {
            String::new()
        };
        let body = self.render(
            "spec: %SPEC1%\n\
             title: Creation flow for the synthesized host\n\
             status: draft\n\
             version: 1\n\
             \n\
             @USES@\
             Define\n\
             \x20 %TERM%: the deterministic identifier minted when the host stores a record\n\
             \n\
             Boundary\n\
             \x20 in: record creation and identifier minting\n\
             \x20 out: analytics and reporting\n\
             \n\
             Rule R1.mint [pending]\n\
             \x20 Given a caller submits a valid payload\n\
             \x20 Then the host MUST mint a {%TERM%} and store the record\n\
             \x20   MUST unique: the minted {%TERM%} MUST NOT collide with an existing one\n\
             \n\
             Rule R2.reject [pending]\n\
             \x20 Given a caller submits a malformed payload\n\
             \x20 Then the host MUST reject the request without storing anything\n",
        );
        body.replace("@USES@", &uses)
    }

    fn spec2_content(&self) -> String {
        self.render(
            "spec: %SPEC2%\n\
             title: Resolution flow for the synthesized host\n\
             status: draft\n\
             version: 1\n\
             \n\
             uses { component:%CONTROLLER% } from %DOMAIN%\n\
             \n\
             Depends on\n\
             \x20 %SPEC1% >= 1\n\
             \n\
             Rule R1.resolve [pending]\n\
             \x20 Given a stored {%SPEC1%.%TERM%} is requested\n\
             \x20 Then the host MUST return the stored record\n\
             \n\
             Rule R2.miss [pending]\n\
             \x20 Given an unknown identifier is requested\n\
             \x20 Then the host MUST answer with a not-found response\n",
        )
    }

    fn constitution_content(&self) -> String {
        self.render(
            "spec: %CONST%\n\
             title: Governance constitution for the synthesized host\n\
             status: draft\n\
             version: 1\n\
             kind: constitution\n\
             \n\
             Boundary\n\
             \x20 in: baseline engineering rules for the host\n\
             \x20 out: enforcement machinery\n\
             \n\
             Tiers\n\
             \x20 baseline: R1\n\
             \n\
             Rule R1.tested [pending]\n\
             \x20 Given a component ships behavior\n\
             \x20 Then the component MUST carry at least one automated test\n",
        )
    }

    /// The files a phase introduces — exactly those, nothing else (spec
    /// Define `transition`). `Initialized` is empty because P0→P1 is
    /// CLI-mediated: the real `mast spec init` stages that phase's artifacts
    /// (R5 `cli_mediated_init`).
    pub fn files_introduced_at(&self, phase: Phase) -> Vec<StagedFile> {
        match phase {
            Phase::Bare => self.host_files(),
            Phase::Initialized => Vec::new(),
            Phase::Architecture => vec![StagedFile {
                path: self.render("specs/%DOMAIN%.march"),
                content: self.march_content(false),
            }],
            Phase::Vocabulary => vec![StagedFile {
                path: "specs/vocabulary.mtypes".into(),
                content: self.vocabulary_content(),
            }],
            Phase::Specified => vec![StagedFile {
                path: self.render("specs/%SPEC1%.mspec"),
                content: self.spec1_content(false),
            }],
            Phase::Attached => vec![StagedFile {
                path: self.render("specs/%SPEC1%.mspec"),
                content: self.spec1_content(true),
            }],
            Phase::Governed => vec![
                StagedFile {
                    path: self.render("specs/%CONST%.mspec"),
                    content: self.constitution_content(),
                },
                StagedFile {
                    path: self.render("specs/%DOMAIN%.march"),
                    content: self.march_content(true),
                },
            ],
            Phase::Linked => vec![StagedFile {
                path: self.render("specs/%SPEC2%.mspec"),
                content: self.spec2_content(),
            }],
        }
    }

    // ── expectation rendering ──────────────────────────────────────────────

    /// Resolve a symbolic count for a phase. The `EdgeTypes` values at P1/P2
    /// pin the `spec init` scaffold (three seeded edge types) — a
    /// binary-behavior pin, deliberately not derived from this scenario.
    pub fn resolve_count(&self, phase: Phase, kind: CountKind) -> u64 {
        match kind {
            CountKind::Specs => match phase {
                Phase::Bare | Phase::Initialized | Phase::Architecture | Phase::Vocabulary => 0,
                Phase::Specified | Phase::Attached => 1,
                Phase::Governed => 2,
                Phase::Linked => 3,
            },
            CountKind::Domains => match phase {
                Phase::Bare | Phase::Initialized => 0,
                Phase::Architecture
                | Phase::Vocabulary
                | Phase::Specified
                | Phase::Attached
                | Phase::Governed
                | Phase::Linked => 1,
            },
            CountKind::EdgeTypes => match phase {
                Phase::Bare => 0,
                Phase::Initialized | Phase::Architecture => 3,
                Phase::Vocabulary
                | Phase::Specified
                | Phase::Attached
                | Phase::Governed
                | Phase::Linked => 2 + self.extra_edge_types.len() as u64,
            },
        }
    }

    fn rules_at(&self, phase: Phase) -> u64 {
        match phase {
            Phase::Bare | Phase::Initialized | Phase::Architecture | Phase::Vocabulary => 0,
            Phase::Specified | Phase::Attached => 2,
            Phase::Governed => 3,
            Phase::Linked => 5,
        }
    }

    fn stats_block(&self, phase: Phase) -> String {
        let specs = self.resolve_count(phase, CountKind::Specs);
        let rules = self.rules_at(phase);
        let defines = if specs > 0 { 1 } else { 0 };
        let deps = if phase == Phase::Linked { 1 } else { 0 };
        let constitutions = if specs >= 2 { 1 } else { 0 };
        let mut out = format!("specs: {specs}\n");
        if specs > 0 {
            out.push_str(&format!("  draft: {specs}\n"));
        }
        out.push_str(&format!("rules: {rules}\n"));
        if rules > 0 {
            out.push_str(&format!("  pending: {rules}\n"));
        }
        out.push_str(&format!(
            "refs: 0\ntargets: 0\ndeps: {deps}\ndefines: {defines}\ninvariants: 0\n"
        ));
        out.push_str(&format!(
            "governance:\n  constitutions: {constitutions}\n  governed_specs: 0\n  governed_specs_raw: 0\n"
        ));
        out.push_str("  compliance:\n    certified: 0\n    pending: 0\n    waived: 0\n");
        out
    }

    fn spec_read_body(&self, phase: Phase) -> String {
        let attached = phase >= Phase::Attached;
        let depended_on_by = if phase == Phase::Linked {
            format!("  {}\n", self.spec2())
        } else {
            "  (none)\n".to_string()
        };
        let mut out = self.spec1_content(attached);
        out.push_str("\n--- Inbound ---\n");
        out.push_str(&format!("Depended on by:\n{depended_on_by}"));
        out.push_str("Extended by:\n  (none)\n");
        out.push_str("Shares targets with:\n  (none)\n");
        out.push_str("Referenced by:\n  (none)\n");
        out.push_str("Cited by:\n  (none)\n");
        // `spec1` is a `.mspec` with no L6 components, so no domain imports it
        // via `uses`; its `Used by:` inbound category is always empty.
        out.push_str("Used by:\n  (none)\n");
        out
    }

    /// Render one side (stdout or stderr) of a cell to the exact expected
    /// text for this scenario at `phase`. `%ROOT%` placeholders survive into
    /// the output; the engine normalizes observations to match.
    pub fn expected_text(&self, phase: Phase, spec: &OutputSpec) -> String {
        match spec {
            OutputSpec::Empty => String::new(),
            OutputSpec::Count(kind) => format!("{}\n", self.resolve_count(phase, *kind)),
            OutputSpec::Lines(lines) => {
                let mut out = String::new();
                for line in lines {
                    out.push_str(&self.render(line));
                    out.push('\n');
                }
                out
            }
            OutputSpec::StagedSpecBody => self.spec_read_body(phase),
            OutputSpec::StatsBlock => self.stats_block(phase),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// R2 `invariant.deterministic`: same seed, byte-identical plan.
    #[test]
    fn same_seed_same_plan() {
        for seed in 0..64u64 {
            assert_eq!(Scenario::from_seed(seed), Scenario::from_seed(seed));
            for phase in Phase::ALL {
                assert_eq!(
                    Scenario::from_seed(seed).files_introduced_at(phase),
                    Scenario::from_seed(seed).files_introduced_at(phase),
                );
            }
        }
    }

    /// Seeds actually vary the freedom axes (R10 `freedom_axes`, partial).
    #[test]
    fn seeds_vary_names_and_vocabulary() {
        let plans: Vec<Scenario> = (0..32).map(Scenario::from_seed).collect();
        let domains: std::collections::BTreeSet<_> =
            plans.iter().map(|s| s.domain.clone()).collect();
        let vocab_sizes: std::collections::BTreeSet<_> =
            plans.iter().map(|s| s.extra_edge_types.len()).collect();
        assert!(domains.len() > 1, "seed does not vary the domain");
        assert!(vocab_sizes.len() > 1, "seed does not vary the vocabulary");
    }

    /// Invariant I1 `sandboxed`: every staged path stays under the root.
    #[test]
    fn staged_paths_are_relative_and_contained() {
        for seed in 0..64u64 {
            let s = Scenario::from_seed(seed);
            for phase in Phase::ALL {
                for f in s.files_introduced_at(phase) {
                    assert!(!f.path.starts_with('/'), "absolute path: {}", f.path);
                    assert!(!f.path.contains(".."), "escaping path: {}", f.path);
                }
            }
        }
    }

    /// P1 stages nothing by hand — the real `mast spec init` owns it (R5
    /// `cli_mediated_init`).
    #[test]
    fn initialized_phase_is_cli_mediated() {
        assert!(Scenario::from_seed(0)
            .files_introduced_at(Phase::Initialized)
            .is_empty());
    }

    proptest! {
        /// Any seed replays to the same plan and stays sandboxed
        /// (R10 `invariant.deterministic`, property-tested via proptest).
        #[test]
        fn any_seed_is_deterministic_and_contained(seed in any::<u64>()) {
            let a = Scenario::from_seed(seed);
            let b = Scenario::from_seed(seed);
            prop_assert_eq!(&a, &b);
            for phase in Phase::ALL {
                for f in a.files_introduced_at(phase) {
                    prop_assert!(!f.path.starts_with('/'));
                    prop_assert!(!f.path.contains(".."));
                }
            }
        }
    }
}
