//! `prose-width` spec R1 `single_default`: the default line-width budget has a
//! single canonical home in `mast-config`. The formatter (`mast-lang-format`)
//! and the linter (`mast-lint-schema`) no longer carry their own copies — they
//! treat width `0` as "no budget" and the CLI threads `mast_config`'s value in.
//! This guard pins that one default so the wired-through value can't silently
//! drift away from 180.

#[test]
fn default_line_width_is_the_single_canonical_180() {
    assert_eq!(mast_config::DEFAULT_LINE_WIDTH, 180);
}
