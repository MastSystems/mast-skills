use mast_cli::{run_hook_block_mspec, HookOp};

#[test]
fn hook_blocks_mspec_read() {
    let payload = r#"{"tool_input":{"file_path":"specs/core.mspec"}}"#;
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_hook_block_mspec(HookOp::Read, &mut payload.as_bytes(), &mut out, &mut err);
    assert_eq!(
        code,
        2,
        "exit code should be 2 for .mspec read; stderr: {}",
        String::from_utf8_lossy(&err)
    );
    let stderr = String::from_utf8_lossy(&err);
    assert!(
        stderr.contains("specs/core.mspec"),
        "stderr should reference blocked path: {}",
        stderr
    );
    assert!(
        stderr.contains("/mast:spec"),
        "stderr should mention /mast:spec skill: {}",
        stderr
    );
}

#[test]
fn hook_blocks_mspec_edit() {
    let payload = r#"{"tool_input":{"file_path":"/tmp/foo.mspec"}}"#;
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_hook_block_mspec(HookOp::Edit, &mut payload.as_bytes(), &mut out, &mut err);
    assert_eq!(code, 2, "exit code should be 2 for .mspec edit");
    let stderr = String::from_utf8_lossy(&err);
    assert!(
        stderr.contains("/mast:spec"),
        "stderr should mention /mast:spec skill: {}",
        stderr
    );
}

#[test]
fn hook_allows_non_mspec() {
    let payload = r#"{"tool_input":{"file_path":"src/main.go"}}"#;
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_hook_block_mspec(HookOp::Read, &mut payload.as_bytes(), &mut out, &mut err);
    assert_eq!(code, 0, "non-.mspec path should be allowed");
    assert!(
        err.is_empty(),
        "stderr should be empty for non-mspec: {}",
        String::from_utf8_lossy(&err)
    );
}

// ─── H1: fail-closed on parse error ─────────────────────────────────────────

#[test]
fn hook_block_mspec_empty_stdin_fails_closed() {
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_hook_block_mspec(HookOp::Read, &mut "".as_bytes(), &mut out, &mut err);
    assert_eq!(
        code,
        2,
        "empty stdin must fail CLOSED (exit 2 = block); stderr: {}",
        String::from_utf8_lossy(&err)
    );
    let stderr = String::from_utf8_lossy(&err);
    assert!(
        !stderr.is_empty(),
        "stderr must explain why the call was blocked"
    );
}

#[test]
fn hook_block_mspec_malformed_json_fails_closed() {
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_hook_block_mspec(
        HookOp::Read,
        &mut "not valid json".as_bytes(),
        &mut out,
        &mut err,
    );
    assert_eq!(
        code,
        2,
        "malformed JSON must fail CLOSED (exit 2 = block); stderr: {}",
        String::from_utf8_lossy(&err)
    );
    let stderr = String::from_utf8_lossy(&err);
    assert!(
        stderr.contains("parse"),
        "stderr should explain the parse failure: {}",
        stderr
    );
}

// ─── H2: cap stdin to a reasonable size ─────────────────────────────────────

#[test]
fn hook_block_mspec_oversized_stdin_rejected() {
    use std::io::Read;
    use std::time::{Duration, Instant};

    // /dev/zero-style infinite reader — emits NUL bytes forever. The hook must
    // not OOM; it must reject before reading more than ~1 MiB.
    struct InfiniteZeros;
    impl Read for InfiniteZeros {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            for b in buf.iter_mut() {
                *b = 0;
            }
            Ok(buf.len())
        }
    }

    let start = Instant::now();
    let mut out = Vec::<u8>::new();
    let mut err = Vec::<u8>::new();
    let code = run_hook_block_mspec(HookOp::Read, &mut InfiniteZeros, &mut out, &mut err);
    let elapsed = start.elapsed();

    assert_eq!(
        code,
        2,
        "oversized stdin must be rejected (exit 2 = block); stderr: {}",
        String::from_utf8_lossy(&err)
    );
    assert!(
        elapsed < Duration::from_secs(1),
        "oversized-stdin rejection must complete in < 1s, took {:?}",
        elapsed
    );
    let stderr = String::from_utf8_lossy(&err);
    assert!(
        stderr.contains("MiB") || stderr.contains("limit") || stderr.contains("too large"),
        "stderr should explain the size cap: {}",
        stderr
    );
}
