#![forbid(unsafe_code)]
use std::collections::HashMap;

use mast_lang_ast::{
    is_core_header_key, Ast, BoundaryEntry, Component, ComponentTypeDecl, Constraint, DefineEntry,
    Dependency, EdgeDecl, EdgeProof, EdgeTypeDecl, ExportEntry, HeaderField, Invariant, MarchFile,
    MtypesFile, OpenMarker, RefEntry, Rule, RuleBinding, RuleSegment, SpecFile, UsesStatement,
    CORE_HEADER_KEYS,
};

/// Corpus-wide S-expression debug printer per the unified-formatter shape.
/// Accepts a root `Ast` value and dispatches on its variant to the per-kind
/// emit helpers (`dump_mspec` / `dump_march` / `dump_mtypes`). Every grammar
/// production and every non-whitespace, non-EOF lexer token appears exactly
/// once in the output for the matching file kind.
pub fn dump(ast: &Ast) -> String {
    match ast {
        Ast::Mspec(sf) => dump_mspec(sf),
        Ast::March(mf) => dump_march(mf),
        Ast::MarchTypes(mf) => dump_mtypes(mf),
    }
}

/// Backward-compat wrapper for the L7-only entry point. Existing callers
/// that hold a `&SpecFile` (CLI debug surface, golden tests) call this
/// without churn. Produces byte-identical output to the pre-Wave-B4
/// `dump(&SpecFile)`.
pub fn dump_spec(sf: &SpecFile) -> String {
    dump_mspec(sf)
}

fn dump_mspec(sf: &SpecFile) -> String {
    let mut p = Printer::new();
    p.spec_file(sf);
    p.buf
}

fn dump_march(mf: &MarchFile) -> String {
    let mut p = Printer::new();
    p.march_file(mf);
    p.buf
}

fn dump_mtypes(mf: &MtypesFile) -> String {
    let mut p = Printer::new();
    p.mtypes_file(mf);
    p.buf
}

struct Printer {
    buf: String,
    depth: usize,
}

impl Printer {
    fn new() -> Self {
        Printer {
            buf: String::new(),
            depth: 0,
        }
    }

    fn indent_str(&self) -> String {
        "  ".repeat(self.depth)
    }

    fn open(&mut self, name: &str) {
        let ind = self.indent_str();
        self.buf.push_str(&ind);
        self.buf.push('(');
        self.buf.push_str(name);
        self.buf.push('\n');
        self.depth += 1;
    }

    fn leaf(&mut self, name: &str, value: &str) {
        let ind = self.indent_str();
        self.buf.push_str(&ind);
        self.buf.push('(');
        self.buf.push_str(name);
        self.buf.push(' ');
        self.buf.push_str(value);
        self.buf.push_str(")\n");
    }

    fn bare(&mut self, tok: &str) {
        let ind = self.indent_str();
        self.buf.push_str(&ind);
        self.buf.push_str(tok);
        self.buf.push('\n');
    }

    fn close(&mut self) {
        self.depth -= 1;
        if self.buf.ends_with('\n') {
            self.buf.pop();
        }
        self.buf.push_str(")\n");
    }

    fn spec_file(&mut self, sf: &SpecFile) {
        self.open("spec_file");
        self.header_from_specfile(sf);
        for u in &sf.uses {
            self.uses_statement(u);
        }
        if !sf.references.is_empty() {
            self.ref_block("references_block", "References", &sf.references);
        }
        if !sf.targets.is_empty() {
            self.ref_block("targets_block", "Targets", &sf.targets);
        }
        if !sf.deps.is_empty() {
            self.depends_block(&sf.deps);
        }
        if sf.exports_pos.is_some() {
            self.exports_block(&sf.exports);
        }
        if !sf.defines.is_empty() {
            self.define_block(&sf.defines);
        }
        if !sf.boundary.is_empty() {
            self.boundary_block(&sf.boundary);
        }
        if let Some(tb) = &sf.tiers {
            if !tb.entries.is_empty() {
                self.tiers_block(tb);
            }
        }
        for block in sf.compliance.iter() {
            self.compliance_block(block);
        }
        for inv in sf.invariant_entries.iter() {
            self.invariant_decl(inv);
        }
        for rule in sf.rules.iter() {
            self.rule(rule);
        }
        self.close();
    }

    /// mast/3 rules-section `Invariant I<n>[.name] [status]` entry. Emits the
    /// `Invariant` keyword, the (possibly dotted) `invariant_id`, an optional
    /// status chip, the body prose, and any inline constraints — covering
    /// every token an invariant declaration contributes.
    fn invariant_decl(&mut self, inv: &Invariant) {
        self.open("invariant_decl");
        self.bare("Invariant");
        let iid = match &inv.id.name {
            Some(name) => format!("I{}.{}", inv.id.n, name),
            None => format!("I{}", inv.id.n),
        };
        self.leaf("invariant_id", &iid);
        if !matches!(inv.status, mast_lang_ast::Lifecycle::Unset) {
            self.open("status_chip");
            self.bare("[");
            self.leaf("invariant_status", inv.status.as_str());
            self.bare("]");
            self.close();
        }
        self.rule_text(&inv.text);
        for c in &inv.constraints {
            self.constraint(c);
        }
        self.close();
    }

    /// mast/3 PR6 `Compliance <constitution>` block. Emits the `Compliance`
    /// keyword, the constitution IDENT, and each attribute entry as a
    /// `key : value` triple so every token an attribute line contributes is
    /// covered (per `lang-debug` golden coverage contract). The waive
    /// justification String token is covered via the `string` leaf.
    fn compliance_block(&mut self, block: &mast_lang_ast::ComplianceBlock) {
        use mast_lang_ast::{ComplianceAttr, MspecCert};
        self.open("compliance_block");
        self.bare("Compliance");
        self.leaf("constitution", &block.constitution);
        match &block.attr {
            ComplianceAttr::MspecCertification(cert) => match cert {
                MspecCert::All => {
                    self.compliance_attr("certified", "yes");
                }
                MspecCert::PerRule {
                    certified,
                    pending,
                    waived,
                } => {
                    if !certified.is_empty() {
                        self.compliance_attr("certified", &Self::fmt_rule_ids(certified));
                    }
                    self.compliance_pending_waive(pending, waived);
                }
            },
            ComplianceAttr::MarchEnforcement {
                tier,
                certified,
                pending,
                waived,
            } => {
                self.compliance_attr("enforces", tier);
                if !certified.is_empty() {
                    self.compliance_attr("certified", &Self::fmt_rule_ids(certified));
                }
                self.compliance_pending_waive(pending, waived);
            }
        }
        self.close();
    }

    /// Emit the optional `pending` attribute and one `waive` attribute per
    /// waived rule. Shared by the `.mspec` per-rule and `.march` enforcement
    /// arms so token coverage and ordering are identical.
    fn compliance_pending_waive(
        &mut self,
        pending: &[mast_lang_ast::RuleId],
        waived: &[(mast_lang_ast::RuleId, String)],
    ) {
        if !pending.is_empty() {
            self.compliance_attr("pending", &Self::fmt_rule_ids(pending));
        }
        for (rid, justification) in waived {
            self.open("compliance_attr");
            self.leaf("identifier", "waive");
            self.bare(":");
            self.leaf("rule_id", &format!("R{}", rid));
            self.leaf("string", justification);
            self.close();
        }
    }

    /// Emit a single non-waive Compliance attribute as
    /// `(compliance_attr (identifier <key>) : (value <value>))`.
    fn compliance_attr(&mut self, key: &str, value: &str) {
        self.open("compliance_attr");
        self.leaf("identifier", key);
        self.bare(":");
        self.leaf("value", value);
        self.close();
    }

    fn fmt_rule_ids(rules: &[mast_lang_ast::RuleId]) -> String {
        rules
            .iter()
            .map(|r| format!("R{}", r))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// L6 `.march` AST: shared front-end + component declarations + optional
    /// `Edges` block. The header is emitted via `header_from_fields` because
    /// `MarchFile` has no typed-convenience header projections.
    fn march_file(&mut self, mf: &MarchFile) {
        self.open("march_file");
        self.header_from_fields(&mf.header_fields);
        for u in &mf.uses {
            self.uses_statement(u);
        }
        if !mf.references.is_empty() {
            self.ref_block("references_block", "References", &mf.references);
        }
        if !mf.targets.is_empty() {
            self.ref_block("targets_block", "Targets", &mf.targets);
        }
        if !mf.deps.is_empty() {
            self.depends_block(&mf.deps);
        }
        if !mf.exports.is_empty() {
            self.exports_block(&mf.exports);
        }
        if !mf.defines.is_empty() {
            self.define_block(&mf.defines);
        }
        if !mf.boundary.is_empty() {
            self.boundary_block(&mf.boundary);
        }
        for c in mf.components.iter() {
            self.component_decl(c);
        }
        if !mf.edges.is_empty() {
            self.edges_block(&mf.edges);
        }
        self.close();
    }

    /// L5 `.mtypes` AST: shared front-end + optional `EdgeTypes` block.
    fn mtypes_file(&mut self, mf: &MtypesFile) {
        self.open("mtypes_file");
        self.header_from_fields(&mf.header_fields);
        for u in &mf.uses {
            self.uses_statement(u);
        }
        if !mf.references.is_empty() {
            self.ref_block("references_block", "References", &mf.references);
        }
        if !mf.targets.is_empty() {
            self.ref_block("targets_block", "Targets", &mf.targets);
        }
        if !mf.deps.is_empty() {
            self.depends_block(&mf.deps);
        }
        if !mf.exports.is_empty() {
            self.exports_block(&mf.exports);
        }
        if !mf.defines.is_empty() {
            self.define_block(&mf.defines);
        }
        if !mf.boundary.is_empty() {
            self.boundary_block(&mf.boundary);
        }
        if !mf.edge_types.is_empty() {
            self.edge_types_block(&mf.edge_types);
        }
        if !mf.component_types.is_empty() {
            self.component_types_block(&mf.component_types);
        }
        self.close();
    }

    fn header_from_specfile(&mut self, sf: &SpecFile) {
        // Build key→value map from header_fields (first occurrence wins).
        let mut by_key: HashMap<String, String> = HashMap::new();
        for hf in &sf.header_fields {
            by_key
                .entry(hf.key.clone())
                .or_insert_with(|| hf.value.clone());
        }
        // Synthesise core fields from typed convenience fields when absent from header_fields.
        macro_rules! add_core {
            ($key:expr, $val:expr, $present:expr) => {
                if $present {
                    by_key.entry($key.to_string()).or_insert_with(|| $val);
                }
            };
        }
        add_core!("lang", sf.lang.clone(), !sf.lang.is_empty());
        add_core!("spec", sf.spec_id.to_string(), !sf.spec_id.is_empty());
        add_core!("title", sf.spec_title.clone(), !sf.spec_title.is_empty());
        add_core!(
            "status",
            sf.status.as_str().to_string(),
            !matches!(sf.status, mast_lang_ast::Lifecycle::Unset)
        );
        if let Some(v) = sf.version {
            by_key
                .entry("version".to_string())
                .or_insert_with(|| v.to_string());
        }
        if let Some(c) = sf.extends.as_ref().filter(|c| !c.spec_id.is_empty()) {
            let v = if let Some(mv) = c.min_version {
                format!("{} >= {}", c.spec_id, mv)
            } else {
                c.spec_id.to_string()
            };
            by_key.entry("extends".to_string()).or_insert(v);
        }

        self.open("header");
        for &key in CORE_HEADER_KEYS {
            if let Some(value) = by_key.get(key) {
                let value = value.clone();
                self.open("header_field");
                self.leaf("identifier", key);
                self.bare(":");
                self.leaf("text_to_eol", &value);
                self.close();
            }
        }
        for hf in &sf.header_fields {
            if is_core_header_key(&hf.key) {
                continue;
            }
            let (key, val) = (hf.key.clone(), hf.value.clone());
            self.open("header_field");
            self.leaf("identifier", &key);
            self.bare(":");
            self.leaf("text_to_eol", &val);
            self.close();
        }
        self.close();
    }

    /// Emit a `header` block from a raw `HeaderField` slice (L6/L5 path).
    /// Core fields (`lang`, `spec`, `title`, `status`, `version`, `extends`)
    /// come first if present, mirroring the canonical L7 order; extension
    /// fields follow in document order.
    fn header_from_fields(&mut self, fields: &[HeaderField]) {
        self.open("header");
        for &core in CORE_HEADER_KEYS {
            if let Some(hf) = fields.iter().find(|h| h.key == core) {
                self.open("header_field");
                self.leaf("identifier", &hf.key);
                self.bare(":");
                self.leaf("text_to_eol", &hf.value);
                self.close();
            }
        }
        for hf in fields {
            if is_core_header_key(&hf.key) {
                continue;
            }
            self.open("header_field");
            self.leaf("identifier", &hf.key);
            self.bare(":");
            self.leaf("text_to_eol", &hf.value);
            self.close();
        }
        self.close();
    }

    fn exports_block(&mut self, entries: &[ExportEntry]) {
        self.open("exports_block");
        self.bare("Exports");
        for e in entries {
            self.leaf("identifier", &e.name);
        }
        self.close();
    }

    fn ref_block(&mut self, node_name: &str, keyword: &str, entries: &[RefEntry]) {
        self.open(node_name);
        self.bare(keyword);
        for e in entries {
            self.ref_entry(e);
        }
        self.close();
    }

    fn ref_entry(&mut self, e: &RefEntry) {
        self.open("ref_entry");
        self.bare("$");
        self.leaf("identifier", &e.symbol);
        self.leaf("file_ref", &e.file_ref);
        self.close();
    }

    fn uses_statement(&mut self, u: &UsesStatement) {
        self.open("uses_statement");
        self.bare("uses");
        self.bare("{");
        for e in &u.entries {
            self.open("uses_entry");
            self.leaf("identifier", e.kind.as_str());
            self.bare(":");
            self.leaf("identifier", &e.name);
            self.close();
        }
        self.bare("}");
        self.bare("from");
        self.leaf("identifier", &u.from);
        self.close();
    }

    fn depends_block(&mut self, deps: &[Dependency]) {
        self.open("depends_block");
        self.bare("Depends");
        self.bare("on");
        for d in deps {
            self.dependency(d);
        }
        self.close();
    }

    fn dependency(&mut self, d: &Dependency) {
        self.open("dependency");
        self.leaf("identifier", d.spec_id.as_str());
        self.open("version_constraint");
        self.bare(">=");
        let min = d.min_version.to_string();
        self.leaf("integer", &min);
        self.close();
        self.close();
    }

    fn define_block(&mut self, entries: &[DefineEntry]) {
        self.open("define_block");
        self.bare("Define");
        for e in entries {
            self.define_entry(e);
        }
        self.close();
    }

    fn define_entry(&mut self, e: &DefineEntry) {
        self.open("define_entry");
        self.leaf("identifier", &e.name);
        self.bare(":");
        self.leaf("text_to_eol", &e.value);
        self.close();
    }

    fn boundary_block(&mut self, entries: &[BoundaryEntry]) {
        self.open("boundary_block");
        self.bare("Boundary");
        for e in entries {
            self.boundary_entry(e);
        }
        self.close();
    }

    fn boundary_entry(&mut self, e: &BoundaryEntry) {
        // Mirrors Go `debug.go:233`: `string(e.Direction)` — emit raw literal,
        // covering In, Out, and Unknown(...) preserved by the parser.
        self.open("boundary_entry");
        self.leaf("identifier", e.direction.as_str());
        self.bare(":");
        self.leaf("text_to_eol", &e.text);
        self.close();
    }

    /// `gov-constitution` R4: emit the `tiers_block` S-expression node so the
    /// debug printer covers every non-whitespace token in a constitution spec
    /// (per `lang-debug` golden coverage contract).
    fn tiers_block(&mut self, tb: &mast_lang_ast::TiersBlock) {
        self.open("tiers_block");
        self.bare("Tiers");
        for e in &tb.entries {
            self.tier_entry(e);
        }
        self.close();
    }

    fn tier_entry(&mut self, e: &mast_lang_ast::TierEntry) {
        self.open("tier_entry");
        self.leaf("identifier", &e.name);
        self.bare(":");
        self.leaf("tier_value", &e.value.to_source_string());
        self.close();
    }

    fn rule(&mut self, r: &Rule) {
        self.open("rule");
        if r.rule_id.get() > 0 {
            self.rule_header(r);
        }
        self.given_clause(r);
        if !r.when.is_empty() {
            self.when_clause(r);
        }
        self.then_clause(r);
        self.close();
    }

    fn rule_header(&mut self, r: &Rule) {
        self.open("rule_header");
        self.bare("Rule");
        // mast/3 `R<n>[.name]`: include the optional `.name` suffix in the
        // rule_id leaf so the dotted IDENT token is fully covered.
        let rid = match &r.name_suffix {
            Some(name) => format!("R{}.{}", r.rule_id, name),
            None => format!("R{}", r.rule_id),
        };
        self.leaf("rule_id", &rid);
        if !matches!(r.rule_status, mast_lang_ast::Lifecycle::Unset) {
            self.status_chip(r);
        }
        self.close();
    }

    fn given_clause(&mut self, r: &Rule) {
        self.open("given_clause");
        self.bare("Given");
        self.clause_body(&r.given);
        // In mast/1 (no rule header), the status chip attaches to Given.
        if r.rule_id.get() == 0 && !matches!(r.rule_status, mast_lang_ast::Lifecycle::Unset) {
            self.status_chip(r);
        }
        self.close();
    }

    fn when_clause(&mut self, r: &Rule) {
        self.open("when_clause");
        self.bare("When");
        self.clause_body(&r.when);
        self.close();
    }

    fn then_clause(&mut self, r: &Rule) {
        self.open("then_clause");
        self.bare("Then");
        self.clause_body(&r.then);
        for c in &r.constraints {
            self.constraint(c);
        }
        for m in &r.open_markers {
            self.open_marker(m);
        }
        self.close();
    }

    /// Dump a rule-clause value. A verbatim `|` block (a single `Text` segment
    /// carrying a newline-joined body, per the parser's `parse_clause_value`)
    /// is rendered as a `pipe_block` structural node — mirroring how
    /// `constraint_value` renders the constraint `|` form — so the gathered
    /// `PIPE_STRING` token is covered exactly once. Inline clauses fall through
    /// to `rule_text`.
    fn clause_body(&mut self, segs: &[RuleSegment]) {
        if let [RuleSegment::Text { value, .. }] = segs {
            if value.contains('\n') {
                self.constraint_value(value);
                return;
            }
        }
        self.rule_text(segs);
    }

    fn rule_text(&mut self, segs: &[RuleSegment]) {
        self.open("rule_text");
        for seg in segs {
            match seg {
                RuleSegment::Text { value, .. } => {
                    self.leaf("text", value);
                }
                RuleSegment::Placeholder { name, .. } => {
                    self.open("placeholder");
                    self.bare("{");
                    self.leaf("name", name);
                    self.bare("}");
                    self.close();
                }
                RuleSegment::Symbol { name, .. } => {
                    self.open("symbol");
                    self.bare("$");
                    self.leaf("name", name);
                    self.close();
                }
                RuleSegment::FileRef { path, .. } => {
                    // `path` already includes the `@file=` prefix.
                    self.leaf("file_ref", path);
                }
                RuleSegment::QuotedString { value, .. } => {
                    // `value` already includes the surrounding `"..."`.
                    self.leaf("string", value);
                }
            }
        }
        self.close();
    }

    fn status_chip(&mut self, r: &Rule) {
        self.open("status_chip");
        self.bare("[");
        self.leaf("rule_status", r.rule_status.as_str());
        for a in &r.anchors {
            self.bare("$");
            self.leaf("identifier", a);
        }
        // mast/3 Phase 4b: `.march`-layer component/port/edge bindings. The
        // `domain.Component` segment arrives as one IDENT; an optional `.port`
        // is an `Illegal(".")` + IDENT pair — emit each to keep per-token
        // coverage exact.
        for bind in &r.bindings {
            self.open("component_ref");
            match bind {
                RuleBinding::Component(c) => {
                    self.leaf("identifier", &format!("{}.{}", c.domain, c.component));
                    if let Some(port) = &c.port {
                        self.bare(".");
                        self.leaf("identifier", port);
                    }
                }
                RuleBinding::Edge(e) => {
                    self.leaf("identifier", &format!("{}.{}", e.domain, e.edge));
                }
            }
            self.close();
        }
        self.bare("]");
        self.close();
    }

    fn constraint(&mut self, c: &Constraint) {
        self.open("constraint");
        if !c.normative.is_empty() {
            self.leaf("normative", c.normative.as_str());
        }
        if c.key.contains('.') {
            self.leaf("dotted_key", &c.key);
        } else {
            self.leaf("identifier", &c.key);
        }
        self.bare(":");
        if c.multiline {
            // Pipe-block body lives as a single Text segment; the
            // flattening accessor returns the raw verbatim body.
            self.constraint_value(&c.value_text());
        } else {
            // Inline constraint values are now `Vec<RuleSegment>`; the
            // S-expression printer renders the same flat form
            // `text_to_eol` had before for byte-parity with goldens.
            self.leaf("text_to_eol", &c.value_text());
        }
        self.close();
    }

    fn constraint_value(&mut self, value: &str) {
        // Render the verbatim multi-line body as a `pipe_block` structural
        // node: one `| <line>` per body line, mirroring the `|` source form.
        self.open("pipe_block");
        for line in value.split('\n') {
            if line.is_empty() {
                self.bare("|");
            } else {
                self.bare(&format!("| {line}"));
            }
        }
        self.close();
    }

    fn open_marker(&mut self, m: &OpenMarker) {
        self.open("open_marker");
        self.bare("open");
        self.bare(":");
        self.leaf("text_to_eol", &m.value);
        self.close();
    }

    // ── L6 body emit ───────────────────────────────────────────────────────

    /// Emit one `component_decl` node per the keyword-position component-kind
    /// shape. Port, expose, and composes attribute lines are nested
    /// productions.
    fn component_decl(&mut self, c: &Component) {
        self.open("component_decl");
        self.leaf("component_kind", c.component_kind.as_str());
        self.leaf("identifier", &c.name);
        if let Some(base) = &c.extends {
            self.bare("extends");
            self.leaf("identifier", base);
        }
        for port in &c.ports {
            self.open("port_attr");
            self.bare("port");
            self.bare(":");
            self.leaf("text_to_eol", port);
            self.close();
        }
        for ex in &c.exposes {
            self.open("expose_attr");
            self.bare("expose");
            self.bare(":");
            self.leaf("text_to_eol", ex);
            self.close();
        }
        if !c.composes.is_empty() {
            self.open("composes_attr");
            self.bare("composes");
            self.bare(":");
            for r in &c.composes {
                self.leaf("identifier", r.as_str());
            }
            self.close();
        }
        self.close();
    }

    /// Emit the `Edges` block per `lang-march` R7. Each entry is an
    /// `edge_line` carrying the edge id, source identifier, the
    /// `arrow_form` (with the new ARROW token), and the destination
    /// identifier.
    fn edges_block(&mut self, edges: &[EdgeDecl]) {
        self.open("edges_block");
        self.bare("Edges");
        for e in edges {
            self.edge_line(e);
        }
        self.close();
    }

    fn edge_line(&mut self, e: &EdgeDecl) {
        self.open("edge_line");
        self.bare("edge");
        self.leaf("identifier", &e.id);
        self.bare(":");
        self.leaf("identifier", &e.from);
        self.open("arrow_form");
        self.bare("-");
        self.bare("[");
        if let Some(t) = &e.edge_type {
            self.leaf("identifier", t);
        }
        self.bare("]");
        self.bare("->");
        self.close();
        self.leaf("identifier", &e.to);
        match &e.proof {
            Some(EdgeProof::FileRef(s)) => self.leaf("file_ref", s),
            Some(EdgeProof::Note(text)) => {
                self.open("edge_note");
                self.bare("note");
                self.bare(":");
                self.leaf("text_to_eol", text);
                self.close();
            }
            None => {}
        }
        self.close();
    }

    // ── L5 body emit ───────────────────────────────────────────────────────

    /// Emit the `EdgeTypes` block per `lang-march` R9. Each entry is an
    /// `edge_type_decl` with an `edge-type` keyword, identifier, and zero
    /// or more `edge_type_attr` (`<key>: <value>`) attribute lines.
    fn edge_types_block(&mut self, edge_types: &[EdgeTypeDecl]) {
        self.open("edge_types_block");
        self.bare("EdgeTypes");
        for et in edge_types {
            self.edge_type_decl(et);
        }
        self.close();
    }

    fn edge_type_decl(&mut self, et: &EdgeTypeDecl) {
        self.open("edge_type_decl");
        self.bare("edge-type");
        self.leaf("identifier", &et.name);
        for (k, v) in &et.attrs {
            self.open("edge_type_attr");
            self.leaf("identifier", k);
            self.bare(":");
            self.leaf("text_to_eol", v);
            self.close();
        }
        self.close();
    }

    fn component_types_block(&mut self, component_types: &[ComponentTypeDecl]) {
        self.open("component_types_block");
        self.bare("ComponentTypes");
        for ct in component_types {
            self.component_type_decl(ct);
        }
        self.close();
    }

    fn component_type_decl(&mut self, ct: &ComponentTypeDecl) {
        self.open("component_type_decl");
        self.bare("component-type");
        self.leaf("identifier", ct.name.as_str());
        for (k, v) in &ct.attrs {
            self.open("component_type_attr");
            self.leaf("identifier", k);
            self.bare(":");
            self.leaf("text_to_eol", v);
            self.close();
        }
        self.close();
    }
}
