#![forbid(unsafe_code)]
use std::io::{Read, Write};

/// Maximum stdin payload size for the block-mspec hook (1 MiB). Anything larger
/// is rejected before being read fully into memory — protects against
/// `mast hook block-mspec --op read < /dev/zero`-style OOM attacks.
const MAX_STDIN_BYTES: u64 = 1024 * 1024;

/// Which file operation the hook is gating. Modeled as a sum type so the
/// "neither read nor edit" state is unrepresentable — clap's ValueEnum
/// rejects any other value at the CLI boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum HookOp {
    Read,
    Edit,
}

impl HookOp {
    /// The stderr message printed when blocking a `.mspec` access. Each variant
    /// owns its message so adding a new op forces filling in this match arm.
    fn block_message(self, path: &str) -> String {
        match self {
            HookOp::Read => format!(
                "Direct Read of {} is blocked. Use /mast:spec \
                (runs `mast spec read`) so inbound relationships are surfaced.",
                path
            ),
            HookOp::Edit => format!(
                "Direct Write/Edit of {} is blocked. Use /mast:spec \
                (runs `mast spec write` or `mast spec patch`) so content is \
                parsed, linted, and canonically formatted before touching disk.",
                path
            ),
        }
    }
}

pub fn run_hook_block_mspec(
    op: HookOp,
    stdin: &mut dyn Read,
    _stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    // H2 — cap stdin at MAX_STDIN_BYTES to avoid OOM on /dev/zero-style input.
    // Read one byte past the cap so we can detect overflow (exactly cap bytes
    // is acceptable; cap+1 means the payload is too large).
    let mut raw = Vec::new();
    let limit = MAX_STDIN_BYTES + 1;
    if let Err(e) = stdin.take(limit).read_to_end(&mut raw) {
        let _ = writeln!(stderr, "hook block-mspec: read stdin: {}", e);
        return 2; // H1 — fail CLOSED on read failure
    }
    if raw.len() as u64 > MAX_STDIN_BYTES {
        let _ = writeln!(
            stderr,
            "hook block-mspec: stdin payload exceeds 1 MiB limit ({} bytes read), rejecting",
            raw.len()
        );
        return 2;
    }

    // H1 — empty stdin is a malformed payload; fail CLOSED so a Claude Code
    // tool call with no JSON body is treated as "block" rather than "allow".
    if raw.is_empty() {
        let _ = writeln!(
            stderr,
            "hook block-mspec: empty stdin payload, blocking tool call (fail-closed)"
        );
        return 2;
    }

    let v: serde_json::Value = match serde_json::from_slice(&raw) {
        Ok(v) => v,
        Err(e) => {
            // H1 — fail CLOSED on parse error. A malformed payload must not
            // bypass the .mspec block.
            let _ = writeln!(
                stderr,
                "hook block-mspec: parse payload: {} (fail-closed)",
                e
            );
            return 2;
        }
    };

    let path = match v["tool_input"]["file_path"].as_str() {
        Some(p) => p.to_string(),
        None => return 0,
    };

    if !path.ends_with(".mspec") {
        return 0;
    }

    let _ = writeln!(stderr, "{}", op.block_message(&path));
    2
}
