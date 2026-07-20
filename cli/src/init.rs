#![forbid(unsafe_code)]
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::Path;

const CLAUDE_HOOK_BLOCK_READ: &str = "mast agent hook read";
const CLAUDE_HOOK_BLOCK_EDIT: &str = "mast agent hook edit";

// `mast agent init` installs only the PreToolUse hook entries in
// .claude/settings.json. All skills ship via the plugin at `plugins/mast/`.
pub fn run_init_claude(
    dir: &str,
    _force: bool,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    let _ = writeln!(
        stderr,
        "warning: `mast agent init` is deprecated; in Claude Code run `/plugin marketplace add mastsystems/mast-skills` then `/plugin install mast@mastsystems` instead"
    );
    let dir = if dir.is_empty() { "." } else { dir };
    let claude_dir = Path::new(dir).join(".claude");
    if let Err(e) = fs::create_dir_all(&claude_dir) {
        let _ = writeln!(stderr, "init claude: {}", e);
        return 1;
    }

    let settings_path = claude_dir.join("settings.json");
    match merge_claude_hooks(&settings_path) {
        Ok(changed) => {
            if changed {
                let _ = writeln!(stdout, "updated {}", display_path(&settings_path));
            } else {
                let _ = writeln!(stdout, "unchanged {}", display_path(&settings_path));
            }
        }
        Err(e) => {
            let _ = writeln!(stderr, "init claude: {}", e);
            return 1;
        }
    }
    0
}

/// Strips leading "./" from path display, matching Go's
/// `filepath.Join(".","...")` → no "./" prefix. Delegates to the workspace
/// shared helper.
fn display_path(p: &Path) -> String {
    let s = p.to_string_lossy();
    mast_internal_utils::path::strip_dot_prefix(&s).to_string()
}

fn merge_claude_hooks(path: &Path) -> Result<bool, String> {
    let raw = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e.to_string()),
    };

    let mut root: serde_json::Map<String, serde_json::Value> = if raw.is_empty() {
        serde_json::Map::new()
    } else {
        match serde_json::from_slice(&raw) {
            Ok(v) => v,
            Err(e) => return Err(format!("parse {}: {}", path.display(), e)),
        }
    };

    let hooks = root
        .entry("hooks")
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    let hooks_map = hooks
        .as_object_mut()
        .ok_or_else(|| "hooks is not an object".to_string())?;

    let pre_list = hooks_map
        .entry("PreToolUse")
        .or_insert_with(|| serde_json::Value::Array(Vec::new()));
    let pre_arr = pre_list
        .as_array_mut()
        .ok_or_else(|| "PreToolUse is not an array".to_string())?;

    let before = serde_json::to_string(pre_arr).unwrap_or_default();
    ensure_hook_entry(pre_arr, "Read", CLAUDE_HOOK_BLOCK_READ);
    ensure_hook_entry(pre_arr, "Write|Edit|MultiEdit", CLAUDE_HOOK_BLOCK_EDIT);
    let after = serde_json::to_string(pre_arr).unwrap_or_default();

    if before == after {
        return Ok(false);
    }

    let out = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    fs::write(path, format!("{}\n", out)).map_err(|e| e.to_string())?;
    Ok(true)
}

fn ensure_hook_entry(pre_list: &mut Vec<serde_json::Value>, matcher: &str, command: &str) {
    for entry in pre_list.iter() {
        if entry["matcher"].as_str() == Some(matcher) {
            if let Some(hooks) = entry["hooks"].as_array() {
                for h in hooks {
                    if h["command"].as_str().map(str::trim) == Some(command) {
                        return;
                    }
                }
            }
        }
    }
    pre_list.push(serde_json::json!({
        "matcher": matcher,
        "hooks": [{"type": "command", "command": command}]
    }));
}
