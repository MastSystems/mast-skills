//! T3.B resolver-level tests: `writeSpec` with `baseFingerprint` CAS guard.
//!
//! Tests the compare-and-swap (CAS) behaviour wired through:
//!   WriteSpecInput.baseFingerprint → Mutation.base_fingerprint →
//!   apply() validate callback → TransactError::Rejected → MutationResult::err
//!
//! A stale fingerprint must cause the write to fail with a baseline-mismatch
//! message; the file must be untouched.
//!
//! A correct fingerprint must allow the write to succeed.

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use http_body_util::BodyExt;
use mast_lang_testutil::{write_file, TempProject};
use mast_persist::CorpusHandle;
use mast_serve::{build_router_full, build_serve_schema};
use std::sync::Arc;
use tower::ServiceExt;

/// Build a router with a repo pointing at the temp project root.
///
/// Uses `build_router_full` with `proj.path` as the `root` so that
/// `graphql_post` injects `RedbPersistBackend` with the correct working
/// directory (matching the pattern in `r_mutation_patch_test.rs`).
/// `build_router_with_repo` always passes `"."` which resolves to the
/// workspace root in tests — wrong for isolated `TempProject` fixtures.
fn router_with_repo(proj: &TempProject) -> axum::Router {
    let (corpus, _) = crate::load_corpus(&proj.path).expect("corpus loads");
    let corpus = Arc::new(corpus);
    let corpus_handle = CorpusHandle::new(corpus.clone());
    let repo = mast_manager::Repository::new(corpus, proj.path.clone());
    let schema = build_serve_schema();
    build_router_full(
        schema,
        corpus_handle,
        Some(repo),
        None,
        false,
        proj.path.clone(),
        false,
    )
}

/// POST a GraphQL mutation and return the response body as a parsed JSON value.
async fn post_mutation_json(router: axum::Router, query: &str) -> serde_json::Value {
    let body = serde_json::json!({ "query": query }).to_string();
    let req = Request::builder()
        .method(Method::POST)
        .uri("/graphql")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .expect("request is well-formed");
    let resp = router.oneshot(req).await.expect("router dispatches");
    assert_eq!(resp.status(), StatusCode::OK);
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let body_str = String::from_utf8(bytes.to_vec()).expect("body is utf-8");
    serde_json::from_str(&body_str).expect("valid json")
}

/// Minimal valid .mspec content for tests.
const SPEC_CONTENT: &str = "spec: test-spec\ntitle: Test Spec\nstatus: pending\nversion: 1\n";

/// T3.B: writeSpec with a STALE baseFingerprint must fail with a
/// baseline-mismatch message and leave the file untouched.
#[tokio::test]
async fn write_spec_with_stale_fingerprint_is_rejected() {
    let proj = TempProject::new();
    // Stage an existing spec file.
    write_file(&proj.path, "test-spec.mspec", SPEC_CONTENT);

    let router = router_with_repo(&proj);

    // Use an obviously wrong (stale) fingerprint.
    let stale_fp = "deadbeefdeadbeef";
    let new_content = "spec: test-spec\ntitle: Updated\nstatus: pending\nversion: 1\n";

    let query = format!(
        r#"mutation {{
            writeSpec(input: {{
                specId: "test-spec",
                content: "{}",
                baseFingerprint: "{}"
            }}) {{ success message baselineMismatch {{ expected found }} }}
        }}"#,
        new_content.replace('\n', "\\n"),
        stale_fp,
    );

    let json = post_mutation_json(router, &query).await;

    // Must fail.
    assert!(
        !json["data"]["writeSpec"]["success"]
            .as_bool()
            .unwrap_or(true),
        "writeSpec with stale fingerprint should fail: {json}"
    );

    // CARD FIX-2: the stale-CAS path now flows through the STRUCTURED
    // `baselineMismatch` envelope (identical to the mask/typed-patch CAS path)
    // so the CLI decoder's `render_cas_mismatch` can emit the R25 message.
    // `expected` MUST echo the caller's stale fingerprint.
    let bm = &json["data"]["writeSpec"]["baselineMismatch"];
    assert!(
        !bm.is_null(),
        "writeSpec stale-CAS rejection must populate the structured baselineMismatch envelope: {json}"
    );
    assert_eq!(
        bm["expected"].as_str().unwrap_or_default(),
        stale_fp,
        "baselineMismatch.expected must echo the caller's stale fingerprint: {json}"
    );
    assert!(
        !bm["found"].as_str().unwrap_or_default().is_empty(),
        "baselineMismatch.found must carry the server's current fingerprint: {json}"
    );

    let msg = json["data"]["writeSpec"]["message"]
        .as_str()
        .unwrap_or_default();
    assert!(
        msg.contains("mismatch"),
        "error should mention 'mismatch': {msg}"
    );
    assert!(
        msg.contains(stale_fp),
        "error should include the stale fingerprint {stale_fp}: {msg}"
    );

    // File must be untouched — still holds the original content.
    let on_disk =
        std::fs::read_to_string(std::path::PathBuf::from(&proj.path).join("test-spec.mspec"))
            .expect("file should still exist");
    assert_eq!(
        on_disk.trim_end(),
        // The pipeline formats the spec, so compare against the formatted
        // round-trip of the original (which is already canonical).
        SPEC_CONTENT.trim_end(),
        "file content must be unchanged after rejected write"
    );
}

/// T3.B: writeSpec with the CORRECT baseFingerprint must succeed.
#[tokio::test]
async fn write_spec_with_correct_fingerprint_succeeds() {
    let proj = TempProject::new();
    write_file(&proj.path, "test-spec.mspec", SPEC_CONTENT);

    // Compute the correct fingerprint for the staged content.
    let correct_fp = mast_internal_utils::content_fingerprint(SPEC_CONTENT.as_bytes());

    let router = router_with_repo(&proj);

    let new_content = "spec: test-spec\ntitle: Updated Title\nstatus: pending\nversion: 1\n";
    let query = format!(
        r#"mutation {{
            writeSpec(input: {{
                specId: "test-spec",
                content: "{}",
                baseFingerprint: "{}"
            }}) {{ success message }}
        }}"#,
        new_content.replace('\n', "\\n"),
        correct_fp,
    );

    let json = post_mutation_json(router, &query).await;

    assert!(
        json["data"]["writeSpec"]["success"]
            .as_bool()
            .unwrap_or(false),
        "writeSpec with correct fingerprint should succeed: {json}"
    );

    // File content must reflect the new content (formatted by pipeline).
    let on_disk =
        std::fs::read_to_string(std::path::PathBuf::from(&proj.path).join("test-spec.mspec"))
            .expect("file should still exist");
    assert!(
        on_disk.contains("Updated Title"),
        "file should contain updated title after successful write"
    );
}
