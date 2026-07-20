use mast_cli::run_init_claude;
use mast_lang_testutil::TempProject;
use std::fs;
use std::path::Path;

fn skill_path(dir: &str, name: &str) -> std::path::PathBuf {
    Path::new(dir)
        .join(".claude")
        .join("skills")
        .join(name)
        .join("SKILL.md")
}

// ─── run_init_claude functional tests ────────────────────────────────────────

#[test]
fn init_creates_hooks_only() {
    let proj = TempProject::new();
    let dir = &proj.path;

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_init_claude(dir, false, &mut out, &mut err);
    assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));

    // `mast agent init` installs only PreToolUse hooks; all skills ship via
    // the plugin at `plugins/mast/`. No skill files should be written.
    assert!(
        !skill_path(dir, "mast-loop").exists(),
        "init must not install any skill files (skills ship via the plugin)"
    );

    // legacy bash assets must NOT be installed (R18 retired them)
    let legacy_paths = [
        Path::new(dir).join("scripts/mast-ralph-loop/run.sh"),
        Path::new(dir).join("scripts/mast-ralph-loop/prompt.md"),
        Path::new(dir).join("scripts/mast-ralph-loop/.gitignore"),
        skill_path(dir, "mast-ralph-loop"),
        skill_path(dir, "run-mast-ralph-loop"),
    ];
    for p in &legacy_paths {
        assert!(
            !p.exists(),
            "legacy artifact must not be installed post-R18: {:?}",
            p
        );
    }

    // settings.json has both PreToolUse matchers
    let settings_path = Path::new(dir).join(".claude/settings.json");
    let settings_raw = fs::read_to_string(&settings_path).expect("settings.json readable");
    let settings: serde_json::Value =
        serde_json::from_str(&settings_raw).expect("settings.json valid JSON");
    let pre = settings["hooks"]["PreToolUse"]
        .as_array()
        .expect("PreToolUse is array");
    let matchers: Vec<&str> = pre.iter().filter_map(|e| e["matcher"].as_str()).collect();
    for want in &["Read", "Write|Edit|MultiEdit"] {
        assert!(
            matchers.contains(want),
            "missing matcher {:?}; got {:?}",
            want,
            matchers
        );
    }
}

#[test]
fn init_is_idempotent() {
    let proj = TempProject::new();
    let dir = &proj.path;

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    assert_eq!(
        run_init_claude(dir, false, &mut out, &mut err),
        0,
        "first run: {}",
        String::from_utf8_lossy(&err)
    );

    let settings_path = Path::new(dir).join(".claude/settings.json");
    let before = fs::read(&settings_path).expect("settings before");

    let mut out2 = Vec::<u8>::new();
    let mut err2 = Vec::<u8>::new();
    assert_eq!(
        run_init_claude(dir, false, &mut out2, &mut err2),
        0,
        "second run: {}",
        String::from_utf8_lossy(&err2)
    );

    let after = fs::read(&settings_path).expect("settings after");
    assert_eq!(
        before, after,
        "settings.json must not change on idempotent re-run"
    );

    let stdout2 = String::from_utf8_lossy(&out2);
    assert!(
        stdout2.contains("unchanged"),
        "second run should report 'unchanged': {}",
        stdout2
    );
}

#[test]
fn init_preserves_existing_hooks_and_permissions() {
    let proj = TempProject::new();
    let dir = &proj.path;
    let claude_dir = Path::new(dir).join(".claude");
    fs::create_dir_all(&claude_dir).unwrap();

    let existing = serde_json::json!({
        "permissions": {"allow": ["Bash(ls *)"]},
        "hooks": {
            "PreToolUse": [
                {"matcher": "Bash", "hooks": [{"type": "command", "command": "custom-gate"}]}
            ]
        }
    });
    let settings_path = claude_dir.join("settings.json");
    fs::write(
        &settings_path,
        serde_json::to_string_pretty(&existing).unwrap(),
    )
    .unwrap();

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    assert_eq!(
        run_init_claude(dir, false, &mut out, &mut err),
        0,
        "stderr: {}",
        String::from_utf8_lossy(&err)
    );

    let got: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&settings_path).unwrap()).unwrap();
    assert!(
        got["permissions"]["allow"].as_array().is_some(),
        "permissions block must be preserved"
    );
    let pre = got["hooks"]["PreToolUse"].as_array().unwrap();
    let matchers: Vec<&str> = pre.iter().filter_map(|e| e["matcher"].as_str()).collect();
    for want in &["Bash", "Read", "Write|Edit|MultiEdit"] {
        assert!(
            matchers.contains(want),
            "matcher {:?} missing; got {:?}",
            want,
            matchers
        );
    }
}

#[test]
fn init_malformed_settings_fails_cleanly() {
    let proj = TempProject::new();
    let dir = &proj.path;
    let claude_dir = Path::new(dir).join(".claude");
    fs::create_dir_all(&claude_dir).unwrap();
    let settings_path = claude_dir.join("settings.json");
    let bad = b"{not valid json";
    fs::write(&settings_path, bad).unwrap();

    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_init_claude(dir, false, &mut out, &mut err);
    assert_eq!(code, 1, "malformed settings.json should exit 1");
    let stderr = String::from_utf8_lossy(&err);
    assert!(
        stderr.contains("parse"),
        "stderr should mention parse failure: {}",
        stderr
    );

    let got = fs::read(&settings_path).expect("settings still readable");
    assert_eq!(got, bad, "malformed settings.json must be left untouched");
}
