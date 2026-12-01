//! Bounded `tracing` subscriber layer forwarding structured events to the Live Trace Drawer.

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use protocol_schema::{
    MAX_SAFE_JS_INT, MAX_TRACE_MESSAGE_BYTES, MAX_TRACE_TARGET_BYTES, TraceLevel, TraceLogEvent,
};
use tokio::sync::broadcast;
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;

use crate::TRACE_BROADCAST_CAPACITY;

/// Creates the global bounded broadcast channel for Live Trace Drawer events.
#[must_use]
pub fn new_trace_channel() -> (
    broadcast::Sender<TraceLogEvent>,
    broadcast::Receiver<TraceLogEvent>,
) {
    broadcast::channel(TRACE_BROADCAST_CAPACITY)
}

/// `tracing_subscriber::Layer` forwarding workspace `INFO`/`WARN`/`ERROR` events into a
/// bounded [`broadcast::Sender<TraceLogEvent>`] with UTF-8-safe length clamping.
pub struct TraceForwardLayer {
    tx: broadcast::Sender<TraceLogEvent>,
}

impl TraceForwardLayer {
    /// Creates a new forwarding layer publishing into `tx`.
    #[must_use]
    pub const fn new(tx: broadcast::Sender<TraceLogEvent>) -> Self {
        Self { tx }
    }
}

impl<S: Subscriber> Layer<S> for TraceForwardLayer {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let meta = event.metadata();
        let target = meta.target();
        if !is_workspace_target(target) {
            return;
        }

        let level = match *meta.level() {
            Level::ERROR => TraceLevel::Error,
            Level::WARN => TraceLevel::Warn,
            Level::INFO => TraceLevel::Info,
            Level::DEBUG | Level::TRACE => return,
        };

        let mut visitor = BoundedMessageVisitor::default();
        event.record(&mut visitor);

        let message = if visitor.buf.is_empty() {
            truncate_utf8(meta.name(), MAX_TRACE_MESSAGE_BYTES)
        } else {
            visitor.buf
        };

        let log_event = TraceLogEvent {
            ts_us: now_unix_us(),
            level,
            target: truncate_utf8(target, MAX_TRACE_TARGET_BYTES),
            message,
        };

        // Non-blocking: drops when no receivers exist or oldest entries roll off the ring.
        let _ = self.tx.send(log_event);
    }
}

fn is_workspace_target(target: &str) -> bool {
    target.starts_with("server_control")
        || target.starts_with("lab_loadtest")
        || target.starts_with("telemetry_alloc")
        || target.starts_with("protocol_schema")
}

/// Truncates `s` to at most `max_bytes` bytes on a valid UTF-8 character boundary.
#[must_use]
pub fn truncate_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    match s.get(..end) {
        Some(prefix) => prefix.to_owned(),
        None => String::new(),
    }
}

#[derive(Default)]
struct BoundedMessageVisitor {
    buf: String,
}

impl BoundedMessageVisitor {
    fn push_bounded(&mut self, text: &str) {
        let remaining = MAX_TRACE_MESSAGE_BYTES.saturating_sub(self.buf.len());
        if remaining == 0 {
            return;
        }
        let clipped = truncate_utf8_slice(text, remaining);
        self.buf.push_str(clipped);
    }
}

impl fmt::Write for BoundedMessageVisitor {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if self.buf.len() >= MAX_TRACE_MESSAGE_BYTES {
            return Err(fmt::Error);
        }
        self.push_bounded(s);
        if self.buf.len() >= MAX_TRACE_MESSAGE_BYTES {
            Err(fmt::Error)
        } else {
            Ok(())
        }
    }
}

impl Visit for BoundedMessageVisitor {
    fn record_str(&mut self, field: &Field, value: &str) {
        if self.buf.len() >= MAX_TRACE_MESSAGE_BYTES {
            return;
        }
        if !self.buf.is_empty() {
            self.push_bounded(" ");
        }
        if field.name() == "message" {
            self.push_bounded(value);
        } else {
            self.push_bounded(field.name());
            self.push_bounded("=");
            self.push_bounded(value);
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if self.buf.len() >= MAX_TRACE_MESSAGE_BYTES {
            return;
        }
        if !self.buf.is_empty() {
            self.push_bounded(" ");
        }
        if field.name() == "message" {
            let _ = fmt::write(self, format_args!("{value:?}"));
        } else {
            self.push_bounded(field.name());
            self.push_bounded("=");
            let _ = fmt::write(self, format_args!("{value:?}"));
        }
    }
}

fn truncate_utf8_slice(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s.get(..end).unwrap_or("")
}

fn now_unix_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_micros().min(u128::from(MAX_SAFE_JS_INT)) as u64)
}
