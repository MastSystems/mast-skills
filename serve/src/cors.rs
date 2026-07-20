//! CORS allowlist + `--bind` security warning per `serve-daemon` R5.
//!
//! Two surfaces live here:
//!
//! * [`build_cors_layer`] — translates an explicit `--cors-origin`
//!   allowlist into a `tower_http::cors::CorsLayer`. Wildcards (`*`)
//!   are rejected per R5 `no_wildcard_cors`; an empty list yields a
//!   permissive same-origin-only configuration (no `Access-Control-
//!   Allow-Origin` header is ever emitted because no origin matches).
//!   The layer applies uniformly to every route, including the
//!   embedded asset routes and `OPTIONS /graphql` preflight per R5
//!   `preflight`.
//!
//! * [`bind_warning_if_non_loopback`] — emits the R5
//!   `warn_on_non_loopback` security warning on stderr when the
//!   operator binds the daemon to a non-loopback address. The text
//!   names `{no_authentication_v1}` so the operator is aware that the
//!   endpoint will accept unauthenticated requests.

use std::io::Write;
use std::net::IpAddr;

use axum::http::{HeaderValue, Method};
use tower_http::cors::{AllowOrigin, CorsLayer};

/// R5 `no_wildcard_cors` carve-out — the literal value `--cors-origin`
/// rejects with a user-error exit code.
pub const WILDCARD: &str = "*";

/// Errors surfaced by [`build_cors_layer`]. Mapped to the
/// `cli-api-contract` R7 exit codes by the dispatch arm.
#[derive(Debug, thiserror::Error)]
pub enum CorsError {
    /// `--cors-origin '*'` is rejected per R5 `no_wildcard_cors`.
    #[error("--cors-origin '*' is not permitted in v1; pass explicit Origin values")]
    WildcardForbidden,
    /// `--cors-origin` value failed to parse as a valid HTTP header
    /// value (control chars, non-visible-ASCII bytes, etc.).
    #[error("--cors-origin value '{value}' is not a valid Origin header")]
    InvalidHeader { value: String },
}

/// Build a `CorsLayer` from the explicit `--cors-origin` allowlist per
/// R5 `cors_origin_flag` + `preflight`. Returns `Ok(None)` when the
/// allowlist is empty — the caller wraps the router without any CORS
/// layer in that case, preserving the same-origin-only default per
/// `{cors_localhost_only}`.
///
/// An origin of `"*"` returns [`CorsError::WildcardForbidden`] so the
/// CLI dispatch arm can map it to exit code 1 per R5 `no_wildcard_cors`.
pub fn build_cors_layer(origins: &[String]) -> Result<Option<CorsLayer>, CorsError> {
    if origins.is_empty() {
        return Ok(None);
    }

    let mut header_values = Vec::with_capacity(origins.len());
    for origin in origins {
        if origin == WILDCARD {
            return Err(CorsError::WildcardForbidden);
        }
        let parsed = HeaderValue::from_str(origin).map_err(|_| CorsError::InvalidHeader {
            value: origin.clone(),
        })?;
        header_values.push(parsed);
    }

    // R5 `preflight`: configure the CorsLayer with the explicit origin
    // list and the methods the daemon actually serves (GET for
    // assets/SPA, POST for GraphQL, OPTIONS for preflight). axum's
    // default request-headers allowlist is empty so we whitelist
    // `content-type` explicitly — the GraphQL request body is
    // `application/json` and the browser preflight will demand it.
    let layer = CorsLayer::new()
        .allow_origin(AllowOrigin::list(header_values))
        .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
        .allow_headers([axum::http::header::CONTENT_TYPE]);
    Ok(Some(layer))
}

/// Emit the R5 `warn_on_non_loopback` security warning on stderr when
/// the daemon is about to bind to a non-loopback address. Returns
/// `true` if a warning was emitted (useful for tests that don't want to
/// re-parse stderr).
pub fn bind_warning_if_non_loopback<W: Write>(bind: IpAddr, mut err: W) -> bool {
    if bind.is_loopback() {
        return false;
    }
    // The warning text names `{no_authentication_v1}` per R5
    // `warn_on_non_loopback` so the operator is reminded that the
    // endpoint accepts unauthenticated requests.
    let _ = writeln!(
        err,
        "mast serve: warning: binding to non-loopback address {bind} \
         exposes the GraphQL endpoint to remote callers; the v1 \
         daemon implements no authentication (see serve-daemon \
         {{no_authentication_v1}})"
    );
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_allowlist_returns_none() {
        let layer = build_cors_layer(&[]).expect("empty allowlist is valid");
        assert!(layer.is_none());
    }

    #[test]
    fn explicit_origin_returns_layer() {
        let layer = build_cors_layer(&["http://localhost:5173".to_string()])
            .expect("explicit origin is valid");
        assert!(layer.is_some());
    }

    #[test]
    fn wildcard_origin_rejected() {
        let err = build_cors_layer(&["*".to_string()]).expect_err("wildcard is rejected");
        assert!(matches!(err, CorsError::WildcardForbidden));
    }

    #[test]
    fn wildcard_mixed_with_explicit_still_rejected() {
        let err = build_cors_layer(&["http://localhost:5173".to_string(), "*".to_string()])
            .expect_err("any wildcard is rejected");
        assert!(matches!(err, CorsError::WildcardForbidden));
    }

    #[test]
    fn invalid_header_value_rejected() {
        // Control characters are illegal in HeaderValue.
        let err = build_cors_layer(&["http://bad\nheader".to_string()])
            .expect_err("invalid header value is rejected");
        match err {
            CorsError::InvalidHeader { value } => assert_eq!(value, "http://bad\nheader"),
            other => panic!("expected InvalidHeader, got {other:?}"),
        }
    }

    #[test]
    fn loopback_emits_no_warning() {
        let mut buf = Vec::new();
        let emitted = bind_warning_if_non_loopback("127.0.0.1".parse().unwrap(), &mut buf);
        assert!(!emitted);
        assert!(buf.is_empty());
    }

    #[test]
    fn ipv6_loopback_emits_no_warning() {
        let mut buf = Vec::new();
        let emitted = bind_warning_if_non_loopback("::1".parse().unwrap(), &mut buf);
        assert!(!emitted);
        assert!(buf.is_empty());
    }

    #[test]
    fn unspecified_address_emits_warning() {
        let mut buf = Vec::new();
        let emitted = bind_warning_if_non_loopback("0.0.0.0".parse().unwrap(), &mut buf);
        assert!(emitted);
        let text = String::from_utf8(buf).unwrap();
        assert!(text.contains("non-loopback"));
        assert!(text.contains("no_authentication_v1"));
    }

    #[test]
    fn public_ip_emits_warning() {
        let mut buf = Vec::new();
        let emitted = bind_warning_if_non_loopback("203.0.113.5".parse().unwrap(), &mut buf);
        assert!(emitted);
        let text = String::from_utf8(buf).unwrap();
        assert!(text.contains("203.0.113.5"));
    }
}
