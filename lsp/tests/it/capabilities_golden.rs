//! Pin the advertised `ServerCapabilities` byte-for-byte against the
//! checked-in golden per `lsp-adapter` R1 `success.initialize_capabilities_byte_pinned`.
//!
//! Drift -> failure. Any intentional change is an amendment to
//! `lsp-adapter` R1 `capability_field_set` followed by a regeneration of
//! `tests/golden/initialize_capabilities.json`.

use mast_lsp::server_capabilities;

const GOLDEN: &str = include_str!("../golden/initialize_capabilities.json");

#[test]
fn initialize_capabilities_match_golden() {
    let advertised = server_capabilities();
    let actual = serde_json::to_string_pretty(&advertised).expect("serialize capabilities");
    let expected = GOLDEN.trim_end_matches('\n');
    assert_eq!(
        actual.trim_end_matches('\n'),
        expected,
        "ServerCapabilities drift from golden. If intentional, amend `lsp-adapter` R1 \
         `capability_field_set` and regenerate `tests/golden/initialize_capabilities.json`."
    );
}

#[test]
fn server_info_name_is_mast_lsp() {
    // `lsp-adapter` R1 pins `serverInfo.name` to the literal "mast-lsp".
    assert_eq!(mast_lsp::SERVER_INFO_NAME, "mast-lsp");
}
