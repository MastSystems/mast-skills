#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

// ── R3: Caller ──────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Caller {
    Cli,
    Http,
    Machine,
    System,
}

// ── R6: Diagnostics ─────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpFinding {
    pub code: String,
    pub message: String,
    pub severity: Severity,
}

#[derive(Clone, Debug)]
pub struct OpResult {
    pub warnings: Vec<OpFinding>,
}

#[derive(Debug, thiserror::Error)]
pub enum OpError {
    #[error("operation rejected with {findings_count} finding(s)", findings_count = findings.len())]
    Rejected { findings: Vec<OpFinding> },
    #[error("persist: {0}")]
    Persist(String),
    #[error("dispatcher shut down")]
    Shutdown,
}

// ── R5: OpKind ──────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpKind {
    Write {
        spec_id: String,
        content: String,
        origin_hint: Option<String>,
    },
    Delete {
        spec_id: String,
    },
}

// ── R2: Context + scope/current ─────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct Context {
    pub caller: Caller,
    pub request_id: String,
    pub trace_id: Option<String>,
}

// SAFETY: Context is Clone + Send + Sync + 'static by construction (all
// fields are owned strings and a fieldless-variant enum).

tokio::task_local! {
    static TASK_LOCAL_CTX: Context;
}

thread_local! {
    static THREAD_LOCAL_CTX: RefCell<Option<Context>> = const { RefCell::new(None) };
}

pub async fn scope<F: Future>(ctx: Context, f: F) -> F::Output {
    TASK_LOCAL_CTX.scope(ctx, f).await
}

pub fn scope_sync<F, R>(ctx: Context, f: F) -> R
where
    F: FnOnce() -> R,
{
    THREAD_LOCAL_CTX.with(|cell| {
        let prev = cell.borrow_mut().replace(ctx);
        let result = f();
        *cell.borrow_mut() = prev;
        result
    })
}

pub fn current() -> Context {
    try_current().expect("op_core::current() called outside of a scope")
}

pub fn try_current() -> Option<Context> {
    TASK_LOCAL_CTX
        .try_with(|c| c.clone())
        .ok()
        .or_else(|| THREAD_LOCAL_CTX.with(|cell| cell.borrow().clone()))
}

// ── R4: OpDispatcher trait ──────────────────────────────────────────────────

pub trait OpDispatcher: Send + Sync {
    fn submit(&self, op: OpKind)
        -> Pin<Box<dyn Future<Output = Result<OpResult, OpError>> + Send>>;
}

// ── R9: Consumer liveness constants ─────────────────────────────────────────

pub const RETRY_BUDGET_PER_MINUTE: u32 = 3;
pub const BACKOFF_BASE: Duration = Duration::from_secs(1);

// ── R7: Entity model (SubEntityRef, PatchRef, PatchOp) ──────────────────────

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubEntityRef {
    pub kind: &'static str,
    pub local_id: String,
    pub content_hash: [u8; 8],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatchOp {
    Add,
    Remove,
    Update,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatchRef {
    pub local_id: String,
    pub op: PatchOp,
}

// ── R10: context_spawn / context_spawn_blocking ─────────────────────────────

pub fn spawn<F>(f: F) -> tokio::task::JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    let ctx = try_current();
    tokio::spawn(async move {
        match ctx {
            Some(c) => scope(c, f).await,
            None => f.await,
        }
    })
}

pub fn spawn_blocking<F, R>(f: F) -> tokio::task::JoinHandle<R>
where
    F: FnOnce() -> R + Send + 'static,
    R: Send + 'static,
{
    let ctx = try_current();
    tokio::task::spawn_blocking(move || match ctx {
        Some(c) => scope_sync(c, f),
        None => f(),
    })
}

// ── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn test_ctx(caller: Caller) -> Context {
        Context {
            caller,
            request_id: "req-001".to_string(),
            trace_id: Some("trace-abc".to_string()),
        }
    }

    // R8/R2: scope + current in async context
    #[tokio::test]
    async fn scope_async_sets_and_reads_context() {
        let ctx = test_ctx(Caller::Http);
        scope(ctx.clone(), async {
            let c = current();
            assert_eq!(c.caller, Caller::Http);
            assert_eq!(c.request_id, "req-001");
            assert_eq!(c.trace_id.as_deref(), Some("trace-abc"));
        })
        .await;
    }

    // R8/R2: scope_sync + current in sync context
    #[test]
    fn scope_sync_sets_and_reads_context() {
        let ctx = test_ctx(Caller::Cli);
        scope_sync(ctx, || {
            let c = current();
            assert_eq!(c.caller, Caller::Cli);
            assert_eq!(c.request_id, "req-001");
        });
    }

    // R8: System caller scope_sync
    #[test]
    fn scope_sync_system_caller() {
        let ctx = test_ctx(Caller::System);
        scope_sync(ctx, || {
            let c = current();
            assert_eq!(c.caller, Caller::System);
        });
    }

    // R10: spawn propagates context
    #[tokio::test]
    async fn spawn_propagates_context() {
        let ctx = test_ctx(Caller::Machine);
        scope(ctx, async {
            let handle = spawn(async {
                let c = current();
                assert_eq!(c.caller, Caller::Machine);
                assert_eq!(c.request_id, "req-001");
            });
            handle.await.unwrap();
        })
        .await;
    }

    // R10: spawn_blocking propagates context
    #[tokio::test]
    async fn spawn_blocking_propagates_context() {
        let ctx = test_ctx(Caller::Cli);
        scope(ctx, async {
            let handle = spawn_blocking(|| {
                let c = current();
                assert_eq!(c.caller, Caller::Cli);
                assert_eq!(c.request_id, "req-001");
            });
            handle.await.unwrap();
        })
        .await;
    }

    // current() panics outside scope
    #[test]
    #[should_panic(expected = "called outside of a scope")]
    fn current_panics_outside_scope() {
        // Ensure thread-local is clean for this thread
        THREAD_LOCAL_CTX.with(|cell| {
            *cell.borrow_mut() = None;
        });
        let _ = current();
    }

    // try_current() returns None outside scope
    #[test]
    fn try_current_returns_none_outside_scope() {
        THREAD_LOCAL_CTX.with(|cell| {
            *cell.borrow_mut() = None;
        });
        // Only safe to test when no task-local is set and no thread-local is set.
        // Since we're in a plain #[test], task-local won't be set.
        assert!(try_current().is_none());
    }

    // R3: All Caller variants
    #[test]
    fn caller_variants() {
        let variants = [Caller::Cli, Caller::Http, Caller::Machine, Caller::System];
        for v in &variants {
            let cloned = v.clone();
            assert_eq!(v, &cloned);
        }
        assert_ne!(Caller::Cli, Caller::Http);
        assert_ne!(Caller::Machine, Caller::System);
    }

    // R5: OpKind variants
    #[test]
    fn op_kind_write_variant() {
        let op = OpKind::Write {
            spec_id: "my-spec".to_string(),
            content: "content here".to_string(),
            origin_hint: Some("full_replace".to_string()),
        };
        if let OpKind::Write {
            spec_id,
            content,
            origin_hint,
        } = &op
        {
            assert_eq!(spec_id, "my-spec");
            assert_eq!(content, "content here");
            assert_eq!(origin_hint.as_deref(), Some("full_replace"));
        } else {
            panic!("expected Write");
        }
    }

    #[test]
    fn op_kind_delete_variant() {
        let op = OpKind::Delete {
            spec_id: "old-spec".to_string(),
        };
        if let OpKind::Delete { spec_id } = &op {
            assert_eq!(spec_id, "old-spec");
        } else {
            panic!("expected Delete");
        }
    }

    // R6: OpError / OpFinding / Severity
    #[test]
    fn op_finding_construction() {
        let f = OpFinding {
            code: "E001".to_string(),
            message: "something broke at line 5".to_string(),
            severity: Severity::Error,
        };
        assert_eq!(f.code, "E001");
        assert_eq!(f.severity, Severity::Error);
    }

    #[test]
    fn op_result_with_warnings() {
        let r = OpResult {
            warnings: vec![OpFinding {
                code: "W001".to_string(),
                message: "minor issue".to_string(),
                severity: Severity::Warning,
            }],
        };
        assert_eq!(r.warnings.len(), 1);
        assert_eq!(r.warnings[0].severity, Severity::Warning);
    }

    #[test]
    fn severity_info_variant() {
        let s = Severity::Info;
        assert_eq!(s, Severity::Info);
    }

    #[test]
    fn op_error_rejected() {
        let e = OpError::Rejected {
            findings: vec![OpFinding {
                code: "V001".to_string(),
                message: "validation failed".to_string(),
                severity: Severity::Error,
            }],
        };
        let msg = format!("{e}");
        assert!(msg.contains("1 finding"));
    }

    #[test]
    fn op_error_persist() {
        let e = OpError::Persist("disk full".to_string());
        let msg = format!("{e}");
        assert!(msg.contains("disk full"));
    }

    #[test]
    fn op_error_shutdown() {
        let e = OpError::Shutdown;
        let msg = format!("{e}");
        assert!(msg.contains("shut down"));
    }

    // R9: liveness constants
    #[test]
    fn liveness_constants() {
        assert_eq!(RETRY_BUDGET_PER_MINUTE, 3);
        assert_eq!(BACKOFF_BASE, Duration::from_secs(1));
    }

    // R7: SubEntityRef / PatchRef / PatchOp
    #[test]
    fn sub_entity_ref_construction() {
        let r = SubEntityRef {
            kind: "rule",
            local_id: "R3".to_string(),
            content_hash: [1, 2, 3, 4, 5, 6, 7, 8],
        };
        assert_eq!(r.kind, "rule");
        assert_eq!(r.local_id, "R3");
    }

    #[test]
    fn patch_ref_construction() {
        let p = PatchRef {
            local_id: "define:token".to_string(),
            op: PatchOp::Add,
        };
        assert_eq!(p.op, PatchOp::Add);

        let p2 = PatchRef {
            local_id: "R1".to_string(),
            op: PatchOp::Remove,
        };
        assert_eq!(p2.op, PatchOp::Remove);

        let p3 = PatchRef {
            local_id: "R2".to_string(),
            op: PatchOp::Update,
        };
        assert_eq!(p3.op, PatchOp::Update);
    }

    // R8: Boundary layer scoping contract demonstrations
    #[test]
    fn cli_boundary_uses_scope_sync() {
        let ctx = Context {
            caller: Caller::Cli,
            request_id: "cli-req-1".to_string(),
            trace_id: None,
        };
        scope_sync(ctx, || {
            let c = current();
            assert_eq!(c.caller, Caller::Cli);
            assert!(c.trace_id.is_none());
        });
    }

    #[tokio::test]
    async fn http_boundary_uses_scope_async() {
        let ctx = Context {
            caller: Caller::Http,
            request_id: "http-req-42".to_string(),
            trace_id: Some("trace-http".to_string()),
        };
        scope(ctx, async {
            let c = current();
            assert_eq!(c.caller, Caller::Http);
            assert_eq!(c.request_id, "http-req-42");
        })
        .await;
    }

    #[test]
    fn system_boundary_uses_scope_sync() {
        let ctx = Context {
            caller: Caller::System,
            request_id: "sys-reload-1".to_string(),
            trace_id: None,
        };
        scope_sync(ctx, || {
            let c = current();
            assert_eq!(c.caller, Caller::System);
            assert_eq!(c.request_id, "sys-reload-1");
        });
    }

    // scope_sync restores previous state
    #[test]
    fn scope_sync_restores_previous_context() {
        let outer = test_ctx(Caller::Cli);
        let inner = Context {
            caller: Caller::System,
            request_id: "inner".to_string(),
            trace_id: None,
        };
        scope_sync(outer, || {
            assert_eq!(current().caller, Caller::Cli);
            scope_sync(inner, || {
                assert_eq!(current().caller, Caller::System);
            });
            assert_eq!(current().caller, Caller::Cli);
        });
    }
}
