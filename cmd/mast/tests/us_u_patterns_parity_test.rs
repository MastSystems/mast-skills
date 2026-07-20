//! ADR-009 Lane U / US-U `list patterns` read test (the final read subcommand).
//!
//! US-U routes `list patterns` (text AND json) through the unified GraphQL
//! transport, reaching 35/35 read subcommands on GraphQL. The json shape is the
//! deliberately *flat* `{kind, participants:[ids], summary, confidence}` record
//! (the retired `#[serde(tag = "shape")]` 17-variant `Participants` union is
//! gone).
//!
//! ADR-009-A1 Phase 2: every read executes IN-PROCESS (presentation-layer v3
//! `read_dispatch`). The `--endpoint` flag and the daemon HTTP read transport
//! are removed, so the prior in-process-vs-HTTP transport-parity assertions are
//! gone. This test now pins the in-process output against the direct-Corpus
//! oracle (text) and validates the flat json shape.

use std::process::Command;

use mast_cli::PatternFormat;
use mast_lang_testutil::{write_file, TempProject};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_mast"))
}

/// Stage a small corpus that yields at least one detected pattern (a
/// parent/child `extends` chain → the `parent-catalog` pattern).
fn stage(proj: &TempProject) {
    write_file(&proj.path, "src/base.rs", "// base\n");
    write_file(&proj.path, "src/child_a.rs", "// a\n");
    write_file(&proj.path, "src/child_b.rs", "// b\n");
    write_file(
        &proj.path,
        "base.mspec",
        concat!(
            "spec: base\n",
            "title: Base\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "Targets\n",
            "  $Base @file=src/base.rs\n",
            "\n",
            "Rule R1 [active $Base]\n",
            "  Given the base subsystem starts\n",
            "  Then it exposes a stable contract\n",
        ),
    );
    for (name, file) in [("child-a", "src/child_a.rs"), ("child-b", "src/child_b.rs")] {
        write_file(
            &proj.path,
            &format!("{}.mspec", name),
            &format!(
                concat!(
                    "spec: {name}\n",
                    "title: Child {name}\n",
                    "status: active\n",
                    "version: 1\n",
                    "extends: base\n",
                    "\n",
                    "Targets\n",
                    "  $Impl @file={file}\n",
                    "\n",
                    "Rule R1 [active $Impl]\n",
                    "  Given the child subsystem starts\n",
                    "  Then it honors the base contract\n",
                ),
                name = name,
                file = file,
            ),
        );
    }
    // A mast.toml so the in-process executor loads the (flat-layout) corpus.
    write_file(&proj.path, "mast.toml", "specs_dir = \".\"\n");
}

/// Run the in-process binary, asserting exit 0.
fn in_process(root: &str, args: &[&str]) -> String {
    let mut cmd = bin();
    cmd.args(["--root", root]);
    cmd.args(args);
    let out = cmd.output().expect("run mast in-process");
    assert!(
        out.status.success(),
        "mast {:?} (in-process) must exit 0; stderr: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("stdout utf8")
}

#[test]
fn list_patterns_json_flat_shape() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();

    for args in [
        vec!["list", "patterns", "--format", "json"],
        vec!["list", "patterns", "--format", "json", "--count"],
        vec![
            "list",
            "patterns",
            "--format",
            "json",
            "--kind",
            "parent-catalog",
        ],
    ] {
        let in_proc = in_process(r, &args);
        // The flat json must parse and (non-count) carry a flat string array.
        if !args.contains(&"--count") {
            let v: serde_json::Value =
                serde_json::from_str(in_proc.trim_end()).expect("patterns json parses");
            let arr = v.as_array().expect("top-level array");
            if let Some(first) = arr.first() {
                assert!(
                    first
                        .get("participants")
                        .and_then(|p| p.as_array())
                        .is_some(),
                    "participants must be a flat array; got {first}"
                );
                assert!(first.get("kind").and_then(|k| k.as_str()).is_some());
                assert!(first.get("confidence").and_then(|c| c.as_f64()).is_some());
                assert!(first.get("summary").and_then(|s| s.as_str()).is_some());
                // The retired tagged-union `shape` discriminator is gone.
                assert!(
                    first.get("shape").is_none(),
                    "flat shape must not carry a `shape` discriminator"
                );
            }
        }
    }
}

#[test]
fn list_patterns_text_matches_oracle() {
    let proj = TempProject::new();
    stage(&proj);
    let r = proj.path.as_str();

    // Text path: in-process output must equal the direct-Corpus oracle.
    let mut o = Vec::new();
    let mut e = Vec::new();
    let code = mast_cli::run_list_patterns(r, "", &PatternFormat::Text, false, &mut o, &mut e);
    assert_eq!(
        code,
        0,
        "oracle exit 0; stderr: {}",
        String::from_utf8_lossy(&e)
    );
    let oracle = String::from_utf8(o).expect("oracle utf8");
    let in_proc = in_process(r, &["list", "patterns"]);
    assert_eq!(
        in_proc, oracle,
        "patterns text in-process must match direct-Corpus oracle\n--- oracle ---\n{}\n--- in-process ---\n{}",
        oracle, in_proc
    );
}
