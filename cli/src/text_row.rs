//! `trait TextRow` — text rendering companion for CLI record types.
//!
//! Each CLI record type implements `TextRow`. `render<T: TextRow>(items,
//! out, err)` is the unified dispatch helper that renders each item via
//! `render_row`. Co-locating the trait + impls here (rather than in producer
//! crates) keeps the dep graph clean — producer crates don't need to depend
//! on `mast-cli`.
//!
//! Every `render_row` impl emits the exact byte sequence (tabs, formatting,
//! status strings, "ref"/"target" kind labels) the historical CLI emitted.

use crate::safe_text::SafeText;
use std::io::{self, Write};

/// Companion to `serde::Serialize` for text-format CLI rendering.
///
/// Each record type implements both — `render<T: TextRow>(...)` writes the
/// text wire shape directly. The implementor renders one or more text lines
/// (Go-parity wire shape); the caller manages composition between rows in
/// a list context. Each impl writes a trailing newline as appropriate to
/// match Go's CLI output byte-for-byte.
pub(crate) trait TextRow {
    /// Render this record as text. Implementations must end with a newline
    /// (or whatever separator Go's CLI emits between rows for that record).
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()>;
}

/// Generic render dispatcher: text-via-TextRow. Returns the R7 CLI exit
/// code: 0 on success, 3 on stdout IO failure.
pub(crate) fn render<T: TextRow>(items: &[T], out: &mut dyn Write, _err: &mut dyn Write) -> i32 {
    for item in items {
        if item.render_row(out).is_err() {
            return 3;
        }
    }
    0
}

// ── String list (used by render_string_list / cited-by / ancestors / etc.)

impl TextRow for String {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        writeln!(w, "{}", SafeText(self.as_str()))
    }
}

// ── mast_store record types ───────────────────────────────────────────────
//
// Free-form text fields (`title`, `value`, `text`, `symbol`, `file_path`)
// are wrapped in `SafeText` so C0 control chars and DEL render as their
// Unicode "control picture" code points instead of raw bytes (M2). Spec
// IDs are constrained-format identifiers and pass through unwrapped to
// preserve byte parity with the Go oracle and existing fixture tests.

impl TextRow for mast_store::SpecRecord {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        writeln!(
            w,
            "{}\t{}\tstatus={}\tv{}\trules={}",
            self.spec_id,
            SafeText(self.title.as_str()),
            self.status.as_str(),
            self.version,
            self.rule_count
        )
    }
}

impl TextRow for mast_store::RuleRecord {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        writeln!(
            w,
            "{}\tR{}\tstatus={}\tconstraints={}",
            self.spec_id,
            self.rule_id,
            self.status.as_str(),
            self.constraint_count
        )
    }
}

impl TextRow for mast_store::RefRecord {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        writeln!(
            w,
            "{}\t${}\t{}",
            self.spec_id,
            SafeText(self.symbol.as_str()),
            SafeText(self.file_path.as_str())
        )
    }
}

impl TextRow for mast_store::TargetRecord {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        writeln!(
            w,
            "{}\t${}\t{}",
            self.spec_id,
            SafeText(self.symbol.as_str()),
            SafeText(self.file_path.as_str())
        )
    }
}

impl TextRow for mast_store::DepRecord {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        writeln!(
            w,
            "{}\t→\t{}\t>={}",
            self.importer_spec_id, self.imported_spec_id, self.min_version
        )
    }
}

impl TextRow for mast_store::ExtRecord {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        writeln!(
            w,
            "{}\textends\t{}",
            self.child_spec_id, self.parent_spec_id
        )
    }
}

impl TextRow for mast_store::DefRecord {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        writeln!(
            w,
            "{}\t{}: {}",
            self.spec_id,
            SafeText(self.name.as_str()),
            SafeText(self.value.as_str())
        )
    }
}

impl TextRow for mast_store::InvRecord {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        writeln!(w, "{}\t{}", self.spec_id, SafeText(self.text.as_str()))
    }
}

// ── mast_inspect record types ─────────────────────────────────────────────

impl TextRow for mast_inspect::ScopeEntry {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        let reason = match self.reason() {
            mast_inspect::Reason::SpecTouched => "spec-touched",
            mast_inspect::Reason::TargetTouched => "target-touched",
        };
        writeln!(
            w,
            "{}\t{}\t{}",
            self.spec_id(),
            reason,
            SafeText(self.path())
        )
    }
}

impl TextRow for mast_inspect::PendingRule {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        writeln!(w, "{}#R{}", self.spec_id, self.rule_id)
    }
}

impl TextRow for mast_inspect::PendingInvariant {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        // `{spec}#I<n>[.name]` — the invariant sibling of `PendingRule`'s
        // `{spec}#R<n>`. `label()` renders `I1` / `I1.single-source`.
        writeln!(w, "{}#{}", self.spec_id, self.label())
    }
}

impl TextRow for mast_inspect::SpecStatus {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        let pending = format_pending_slice(&self.pending_rule_ids, &self.pending_invariant_ids);
        writeln!(
            w,
            "{}\tstatus={}\tpending={}\tfull={}\tgraduate={}",
            self.spec_id,
            self.status.as_str(),
            pending,
            self.fully_implemented,
            self.graduation_eligible,
        )
    }
}

/// Formats the combined pending set as `[<rules> <invariants>]`: bare numeric
/// rule ids first (Go's `%v` `[1 2]` shape), then `I<n>[.name]` invariant labels.
/// Rules stay bare numbers; invariants carry the distinguishing `I` prefix, so
/// `pending=[1 2 I1.single-source]` is unambiguous.
fn format_pending_slice(rule_ids: &[mast_lang_ast::RuleId], inv_ids: &[String]) -> String {
    let mut items: Vec<String> = rule_ids.iter().map(|n| n.get().to_string()).collect();
    items.extend(inv_ids.iter().cloned());
    format!("[{}]", items.join(" "))
}

// ── CLI-private wire-shape adapters ──────────────────────────────────────
//
// A handful of subcommands emit a synthesized text wire shape that does not
// match any producer-side record type — typically because the row includes a
// synthesized `kind` discriminator (refs vs. targets) or omits domain-internal
// fields. These adapters carry borrows from the underlying record so the
// `render(&items, ...)` dispatcher can still use the unified path.

/// Wire-shape adapter for `list cites` (R19).
/// Projects `from` and `to` rule IDs from `CiteRecord`.
pub(crate) struct CitePairRecord {
    pub(crate) from: String,
    pub(crate) to: String,
}

impl CitePairRecord {
    pub(crate) fn from_cite(r: &mast_store::CiteRecord) -> Self {
        // The `to` label depends on the cite target kind: rule cites render as
        // `spec.R<n>`; invariant cites (mast/3 4c) render as `spec.I<n>.name`.
        let to = match &r.target_kind {
            mast_store::CiteTargetKind::Rule => {
                format!("{}.R{}", r.target_spec_id.as_str(), r.target_rule_id.get())
            }
            mast_store::CiteTargetKind::Invariant { name } => {
                format!(
                    "{}.I{}.{}",
                    r.target_spec_id.as_str(),
                    r.target_rule_id.get(),
                    name
                )
            }
        };
        CitePairRecord {
            from: format!("{}.R{}", r.citing_spec_id.as_str(), r.citing_rule_id.get()),
            to,
        }
    }
}

impl TextRow for CitePairRecord {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        writeln!(w, "{}\t→\t{}", self.from, self.to)
    }
}

/// Borrow-only wire-shape adapter for `query symbols`. The `kind`
/// discriminator distinguishes refs from targets in a single combined
/// output array.
pub(crate) struct JsonSymbol<'a> {
    pub(crate) spec_id: &'a str,
    pub(crate) symbol: &'a str,
    pub(crate) kind: &'static str,
    pub(crate) file_path: &'a str,
}

impl TextRow for JsonSymbol<'_> {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        writeln!(
            w,
            "{}\t{}\t${}\t{}",
            self.spec_id,
            self.kind,
            SafeText(self.symbol),
            SafeText(self.file_path)
        )
    }
}

// ── L6 record types (lang-march R14 list_subcommands) ────────────────────
//
// Text rendering for the four new `mast list components|connections|domains|
// edge-types` subcommands. Column shapes are documented inline; missing
// optional fields render as `-` so each row stays tab-separated and grep-able.

impl TextRow for mast_store::DomainData {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        writeln!(
            w,
            "{}\t{}\tstatus={}\tv{}\tcomponents={}\tedges={}\t{}",
            self.spec_id,
            SafeText(self.title.as_str()),
            self.status.as_str(),
            self.version,
            self.component_count,
            self.edge_count,
            SafeText(self.file_path.as_str())
        )
    }
}

impl TextRow for mast_store::ComponentData {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        let ty = self.component_kind.as_str();
        let ports = if self.ports.is_empty() {
            "-".to_string()
        } else {
            self.ports.join(",")
        };
        writeln!(
            w,
            "{}\t{}\t{}\t{}\t{}",
            self.domain_id,
            SafeText(self.name.as_str()),
            SafeText(ty),
            SafeText(ports.as_str()),
            SafeText(self.file_path.as_str())
        )
    }
}

impl TextRow for mast_store::ConnectionData {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        let edge_type = self.edge_type.as_deref().unwrap_or("-");
        writeln!(
            w,
            "{}\t{}\t{}\t{}\t{}\t{}",
            self.domain_id,
            SafeText(self.id.as_str()),
            SafeText(self.from.as_str()),
            SafeText(self.to.as_str()),
            SafeText(edge_type),
            SafeText(self.file_path.as_str())
        )
    }
}

impl TextRow for mast_store::EdgeTypeData {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        let attrs = if self.attrs.is_empty() {
            "-".to_string()
        } else {
            self.attrs
                .iter()
                .map(|(k, v)| format!("{}={}", k, v))
                .collect::<Vec<_>>()
                .join(",")
        };
        writeln!(
            w,
            "{}\t{}\t{}",
            SafeText(self.name.as_str()),
            SafeText(attrs.as_str()),
            SafeText(self.file_path.as_str())
        )
    }
}

impl TextRow for mast_store::ComponentTypeData {
    fn render_row(&self, w: &mut dyn Write) -> io::Result<()> {
        let desc = self.description.as_deref().unwrap_or("-");
        writeln!(
            w,
            "{}\t{}\t{}",
            SafeText(self.name.as_str()),
            SafeText(desc),
            SafeText(self.file_path.as_str())
        )
    }
}

// ── unit tests ────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use mast_inspect::{PendingInvariant, PendingRule, Reason, ScopeEntry, SpecStatus};
    use mast_lang_ast::{Lifecycle, RuleId, SpecId};
    use mast_store::{
        DefRecord, DepRecord, InvRecord, RefRecord, RuleRecord, SpecRecord, TargetRecord,
    };
    use std::collections::HashMap;

    fn render_to_string<T: TextRow>(t: &T) -> String {
        let mut buf = Vec::new();
        t.render_row(&mut buf).unwrap();
        String::from_utf8(buf).unwrap()
    }

    #[test]
    fn string_renders_one_line() {
        assert_eq!(render_to_string(&"hello".to_string()), "hello\n");
    }

    #[test]
    fn spec_record_renders_tab_separated() {
        let sr = SpecRecord {
            spec_id: SpecId::from("foo"),
            title: "Foo Title".to_string(),
            status: Lifecycle::Active,
            version: 2,
            file_path: "/x/foo.mspec".to_string(),
            rule_count: 5,
            ref_count: 0,
            target_count: 0,
            extends_id: SpecId::default(),
            dep_count: 0,
            def_count: 0,
            inv_count: 0,
            custom_fields: HashMap::new(),
            archetype: String::new(),
            certifies: Vec::new(),
            formatted: String::new(),
            mspec_compliance: Box::new(HashMap::new()),
        };
        assert_eq!(
            render_to_string(&sr),
            "foo\tFoo Title\tstatus=active\tv2\trules=5\n"
        );
    }

    #[test]
    fn rule_record_renders_tab_separated() {
        let rr = RuleRecord {
            spec_id: SpecId::from("foo"),
            rule_id: RuleId::new(7),
            status: Lifecycle::Pending,
            constraint_count: 3,
            normative_prefix: None,
            normative_prefixes: Vec::new(),
        };
        assert_eq!(
            render_to_string(&rr),
            "foo\tR7\tstatus=pending\tconstraints=3\n"
        );
    }

    #[test]
    fn ref_record_renders_dollar_symbol() {
        let r = RefRecord {
            spec_id: SpecId::from("foo"),
            symbol: "Bar".to_string(),
            file_path: "src/foo.go".to_string(),
            method: String::new(),
            anchor_kind: mast_lang_ast::AnchorKind::Code,
        };
        assert_eq!(render_to_string(&r), "foo\t$Bar\tsrc/foo.go\n");
    }

    #[test]
    fn target_record_renders_dollar_symbol() {
        let t = TargetRecord {
            spec_id: SpecId::from("foo"),
            symbol: "Bar".to_string(),
            file_path: "src/foo.go".to_string(),
            method: String::new(),
            anchor_kind: mast_lang_ast::AnchorKind::Code,
        };
        assert_eq!(render_to_string(&t), "foo\t$Bar\tsrc/foo.go\n");
    }

    #[test]
    fn dep_record_renders_arrow() {
        let d = DepRecord {
            importer_spec_id: SpecId::from("a"),
            imported_spec_id: SpecId::from("b"),
            min_version: 2,
        };
        assert_eq!(render_to_string(&d), "a\t→\tb\t>=2\n");
    }

    #[test]
    fn def_record_renders_colon_separated() {
        let d = DefRecord {
            spec_id: SpecId::from("foo"),
            name: "K".to_string(),
            value: "v".to_string(),
            exported: false,
            pos: Default::default(),
        };
        assert_eq!(render_to_string(&d), "foo\tK: v\n");
    }

    #[test]
    fn inv_record_renders_tab_separated() {
        let iv = InvRecord {
            spec_id: SpecId::from("foo"),
            ordinal: 1,
            text: "must hold".to_string(),
            inv_id: 0,
            name: None,
            status: Default::default(),
            pos: Default::default(),
        };
        assert_eq!(render_to_string(&iv), "foo\tmust hold\n");
    }

    #[test]
    fn scope_entry_renders_kebab_reason() {
        let e = ScopeEntry::SpecTouched {
            spec_id: SpecId::from("foo"),
            path: "specs/foo.mspec".to_string(),
        };
        assert_eq!(render_to_string(&e), "foo\tspec-touched\tspecs/foo.mspec\n");
        let _ = Reason::SpecTouched; // keep import live
        let e2 = ScopeEntry::TargetTouched {
            spec_id: SpecId::from("foo"),
            spec_path: "specs/foo.mspec".to_string(),
            target_path: "src/handler.go".to_string(),
        };
        assert_eq!(
            render_to_string(&e2),
            "foo\ttarget-touched\tspecs/foo.mspec\n"
        );
    }

    #[test]
    fn pending_rule_renders_pound_r() {
        let p = PendingRule {
            spec_id: SpecId::from("foo"),
            rule_id: RuleId::new(3),
        };
        assert_eq!(render_to_string(&p), "foo#R3\n");
    }

    #[test]
    fn pending_invariant_renders_pound_i() {
        let named = PendingInvariant {
            spec_id: SpecId::from("foo"),
            inv_id: 1,
            name: Some("single-source".to_string()),
        };
        assert_eq!(render_to_string(&named), "foo#I1.single-source\n");
        let bare = PendingInvariant {
            spec_id: SpecId::from("foo"),
            inv_id: 2,
            name: None,
        };
        assert_eq!(render_to_string(&bare), "foo#I2\n");
    }

    #[test]
    fn spec_status_renders_full_line() {
        let s = SpecStatus {
            spec_id: SpecId::from("foo"),
            status: Lifecycle::Pending,
            pending_rule_ids: vec![RuleId::new(1), RuleId::new(2)],
            pending_invariant_ids: vec![],
            fully_implemented: false,
            graduation_eligible: false,
        };
        assert_eq!(
            render_to_string(&s),
            "foo\tstatus=pending\tpending=[1 2]\tfull=false\tgraduate=false\n"
        );
    }

    #[test]
    fn spec_status_combines_pending_rules_and_invariants() {
        let s = SpecStatus {
            spec_id: SpecId::from("foo"),
            status: Lifecycle::Active,
            pending_rule_ids: vec![RuleId::new(1)],
            pending_invariant_ids: vec!["I1.single-source".to_string()],
            fully_implemented: false,
            graduation_eligible: false,
        };
        assert_eq!(
            render_to_string(&s),
            "foo\tstatus=active\tpending=[1 I1.single-source]\tfull=false\tgraduate=false\n"
        );
    }

    #[test]
    fn render_dispatches_text_to_render_row() {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let items = vec!["a".to_string(), "b".to_string()];
        let rc = render(&items, &mut out, &mut err);
        assert_eq!(rc, 0);
        assert_eq!(String::from_utf8(out).unwrap(), "a\nb\n");
    }
}
