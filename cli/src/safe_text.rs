//! M2 — `SafeText` newtype: control-char escaping at the text-format render
//! boundary.
//!
//! **Why this exists.** The text-format CLI renderers (`text_row.rs` and the
//! hand-rolled `query inbound` text path in `query.rs`) emit spec titles and
//! other free-form values via `format!("{}", value)`. Pre-fix, a hostile
//! spec title containing `\x1B[2J\x1B[H` would clear the user's terminal,
//! a NUL byte would truncate downstream `read -d ''` consumers, and CR
//! would overwrite the line. JSON output already escapes via `serde_json`,
//! but the text path passed raw bytes through.
//!
//! **Types-over-conditionals.** Wrapping a borrowed `str` in `SafeText` and
//! relying on its `Display` impl to escape control characters makes the
//! escape automatic at the use site: `format!("{}", SafeText(&spec.title))`
//! cannot accidentally render a raw ESC byte, because the only `Display`
//! the wrapper exposes is the sanitized one. The render-boundary call sites
//! are the place to wrap; producer-side records continue to carry raw
//! `String` (since JSON serialization needs the unsanitized bytes for
//! `serde_json` to escape them itself).
//!
//! **Rendering choice.** Each control char (0x00–0x1F except `\n` and `\t`)
//! and `DEL` (0x7F) is replaced by the corresponding Unicode "control
//! picture" code point (U+2400 + ord, with U+2421 for DEL). This shows
//! the user the byte's intent visibly without permitting arbitrary terminal
//! escape execution.
//!
//! `\n` and `\t` are preserved because rows often contain them as legitimate
//! formatting (the `TextRow` impls themselves emit `\t` between fields).

use std::fmt::{self, Write};

/// Wraps a `&str` so its `Display` impl escapes C0 control chars (except
/// `\n` and `\t`) and DEL using Unicode "control picture" code points.
///
/// Use this at the text-format render boundary for any free-form string
/// that originated outside the renderer (spec titles, value fields, file
/// paths from disk, etc.). Producer-side records keep the raw bytes so
/// `serde_json` can escape them properly for JSON output.
pub(crate) struct SafeText<'a>(pub(crate) &'a str);

impl fmt::Display for SafeText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for ch in self.0.chars() {
            match ch {
                // Preserve newline and tab — legitimate formatting.
                '\n' | '\t' => f.write_str(&ch.to_string())?,
                // C0 controls (0x00..0x1F) → Unicode control pictures
                // (U+2400 .. U+241F).
                c if (c as u32) < 0x20 => {
                    let cp = 0x2400 + c as u32;
                    if let Some(picture) = char::from_u32(cp) {
                        write!(f, "{}", picture)?;
                    } else {
                        // Defensive — should be unreachable for c < 0x20.
                        write!(f, "\\u{{{:04X}}}", c as u32)?;
                    }
                }
                // DEL (0x7F) → U+2421 (SYMBOL FOR DELETE).
                '\u{007F}' => f.write_str("\u{2421}")?,
                c => f.write_char(c)?,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(t: &str) -> String {
        format!("{}", SafeText(t))
    }

    #[test]
    fn ansi_esc_replaced_by_control_picture() {
        // ESC (U+001B) → U+241B.
        let out = s("a\x1bb");
        assert_eq!(out, "a\u{241b}b");
        assert!(!out.contains('\x1b'));
    }

    #[test]
    fn nul_replaced_by_control_picture() {
        // NUL (U+0000) → U+2400.
        let out = s("a\x00b");
        assert_eq!(out, "a\u{2400}b");
        assert!(!out.contains('\x00'));
    }

    #[test]
    fn cr_replaced_by_control_picture() {
        // CR (U+000D) → U+240D.
        let out = s("a\rb");
        assert_eq!(out, "a\u{240d}b");
        assert!(!out.contains('\r'));
    }

    #[test]
    fn newline_and_tab_preserved() {
        assert_eq!(s("a\nb"), "a\nb");
        assert_eq!(s("a\tb"), "a\tb");
    }

    #[test]
    fn del_replaced_by_control_picture() {
        // DEL (U+007F) → U+2421.
        let out = s("a\x7fb");
        assert_eq!(out, "a\u{2421}b");
        assert!(!out.contains('\x7f'));
    }

    #[test]
    fn high_chars_passed_through() {
        // Non-ASCII letters, emoji, etc. should be emitted verbatim.
        assert_eq!(s("café"), "café");
        assert_eq!(s("π"), "π");
    }

    #[test]
    fn full_ansi_sequence_neutralized() {
        // Real-world hostile title: ESC[2J ESC[H = clear screen + home.
        let out = s("\x1b[2J\x1b[Hpwn");
        assert!(!out.contains('\x1b'), "ESC byte must not survive");
        // Brackets and letters pass through unchanged.
        assert!(out.contains('['));
        assert!(out.contains("pwn"));
    }
}
