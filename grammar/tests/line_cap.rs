/// The EBNF grammar must stay under 200 lines (hard budget).
/// Raised from 100 to 200 by lang-march R2 to fit the unified
/// grammar covering .mspec, .march, and .mtypes file kinds.
#[test]
fn grammar_line_count_under_200() {
    let line_count = mast_grammar::EBNF.lines().count();
    assert!(
        line_count <= 200,
        "grammar/spec.ebnf exceeds 200-line budget: {} lines",
        line_count
    );
}

/// The mast/3 grammar (the file the migration ships) must stay within the
/// same 200-line hard budget. Prep 5 additionally reclaims real headroom:
/// it must sit at or below 190 lines so future productions have room to land.
#[test]
fn grammar_v3_line_count_under_200() {
    let line_count = mast_grammar::EBNF_V3.lines().count();
    assert!(
        line_count <= 200,
        "grammar/spec-v3.ebnf exceeds 200-line budget: {} lines",
        line_count
    );
    assert!(
        line_count <= 190,
        "grammar/spec-v3.ebnf must keep >=10 lines of headroom (<=190): {} lines",
        line_count
    );
}

/// R1: grammar defines `cites_clause` and `cite_entry` productions, and the
/// `rule` production wraps `cites_clause` as optional (backward compatible).
#[test]
fn grammar_has_cites_clause_productions() {
    let ebnf = mast_grammar::EBNF;
    assert!(
        ebnf.contains(
            r#"cites_clause  = indent , "Cites" , cite_entry , { "," , cite_entry } , newline ;"#
        ),
        "grammar must define cites_clause production"
    );
    assert!(
        ebnf.contains(
            r#"cite_entry    = identifier , "." , ( "R" , integer | "I" , integer , "." , identifier ) ;"#
        ),
        "grammar must define cite_entry production (rule + invariant forms)"
    );
    assert!(
        ebnf.contains("[ cites_clause ]"),
        "rule production must wrap cites_clause as optional"
    );
}
