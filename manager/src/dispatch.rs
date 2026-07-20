//! Dispatcher implementations for submitting operations across task boundaries.
//!
//! Two dispatchers are provided:
//!
//! - [`ChannelDispatcher`] — backed by `tokio::sync::mpsc`, captures the
//!   ambient [`Context`](mast_internal_op_core::Context) at submit time and
//!   re-establishes it in the consumer loop before processing each operation.
//!
//! - [`DirectDispatcher`] — executes operations inline on the calling task.
//!   Context flows naturally since no task boundary is crossed.
//!
//! Both implement [`OpDispatcher`](mast_internal_op_core::OpDispatcher).
//!
//! Implements manager-transact R21.

use mast_internal_op_core::{Context, OpDispatcher, OpError, OpKind, OpResult};
use std::future::Future;
use std::pin::Pin;
use tokio::sync::{mpsc, oneshot};

// ── Internal message type ───────────────────────────────────────────────────

struct Envelope {
    ctx: Context,
    op: OpKind,
    reply: oneshot::Sender<Result<OpResult, OpError>>,
}

// ── ChannelConsumer ─────────────────────────────────────────────────────────

/// The receiving half of a [`ChannelDispatcher`].
///
/// Returned by [`ChannelDispatcher::new`] and consumed by
/// [`ChannelConsumer::run`] which drives the consumer loop.
pub struct ChannelConsumer {
    rx: mpsc::Receiver<Envelope>,
}

impl ChannelConsumer {
    /// Run the consumer loop, processing envelopes until the channel closes.
    ///
    /// `handler` is called for each operation inside a re-scoped context
    /// (R21 `rescope_in_consumer`).  After re-scoping, all code in the
    /// handler can call `mast_internal_op_core::current()` and receive the
    /// original caller context (R21 `context_available_in_pipeline`).
    pub async fn run<H, Fut>(mut self, handler: H)
    where
        H: Fn(OpKind) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<OpResult, OpError>> + Send,
    {
        while let Some(envelope) = self.rx.recv().await {
            let Envelope { ctx, op, reply } = envelope;

            let result = mast_internal_op_core::scope(ctx, async { handler(op).await }).await;

            let _ = reply.send(result);
        }
    }
}

// ── ChannelDispatcher ───────────────────────────────────────────────────────

/// Async dispatcher backed by `tokio::sync::mpsc`.
///
/// The `submit` method captures the ambient [`Context`] at call time and
/// sends it alongside the operation through the channel (R21
/// `capture_at_submit`).  The consumer loop (started via
/// [`ChannelConsumer::run`]) calls
/// `mast_internal_op_core::scope(captured_ctx, ...)` before processing each
/// operation (R21 `rescope_in_consumer`), so all code in the pipeline can
/// call `mast_internal_op_core::current()` and receive the original caller
/// context (R21 `context_available_in_pipeline`).
pub struct ChannelDispatcher {
    tx: mpsc::Sender<Envelope>,
}

impl ChannelDispatcher {
    /// Create a new `ChannelDispatcher` with the given buffer capacity.
    ///
    /// Returns the dispatcher and a [`ChannelConsumer`] that must be driven
    /// via [`ChannelConsumer::run`].
    pub fn new(buffer: usize) -> (Self, ChannelConsumer) {
        let (tx, rx) = mpsc::channel(buffer);
        (Self { tx }, ChannelConsumer { rx })
    }
}

impl OpDispatcher for ChannelDispatcher {
    fn submit(
        &self,
        op: OpKind,
    ) -> Pin<Box<dyn Future<Output = Result<OpResult, OpError>> + Send>> {
        let tx = self.tx.clone();
        Box::pin(async move {
            let ctx = mast_internal_op_core::current();

            let (reply_tx, reply_rx) = oneshot::channel();

            tx.send(Envelope {
                ctx,
                op,
                reply: reply_tx,
            })
            .await
            .map_err(|_| OpError::Shutdown)?;

            reply_rx.await.map_err(|_| OpError::Shutdown)?
        })
    }
}

// ── DirectDispatcher ────────────────────────────────────────────────────────

/// Synchronous dispatcher that executes operations inline.
///
/// Since no task boundary is crossed, the ambient context flows naturally —
/// any code in the handler can call `mast_internal_op_core::current()` and
/// see the context that was active at the call site.
pub struct DirectDispatcher<H> {
    handler: H,
}

impl<H, Fut> DirectDispatcher<H>
where
    H: Fn(OpKind) -> Fut + Send + Sync,
    Fut: Future<Output = Result<OpResult, OpError>> + Send + 'static,
{
    pub fn new(handler: H) -> Self {
        Self { handler }
    }
}

impl<H, Fut> OpDispatcher for DirectDispatcher<H>
where
    H: Fn(OpKind) -> Fut + Send + Sync,
    Fut: Future<Output = Result<OpResult, OpError>> + Send + 'static,
{
    fn submit(
        &self,
        op: OpKind,
    ) -> Pin<Box<dyn Future<Output = Result<OpResult, OpError>> + Send>> {
        Box::pin((self.handler)(op))
    }
}
