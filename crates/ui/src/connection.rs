//! Bridge between the network adapter and the UI thread.
//!
//! A [`ChatSource`] runs on a Tokio runtime owned by the controller. Its events
//! are forwarded to a channel the UI drains once per frame, and every forwarded
//! event asks egui for a repaint so the window stays responsive without polling
//! at a fixed frame rate.

use std::sync::Arc;

use live_chat_core::source::{ChatSource, EventReceiver};
use live_chat_core::SessionState;

/// Creates a fresh adapter for every connection attempt.
pub type SourceFactory = Arc<dyn Fn() -> Box<dyn ChatSource> + Send + Sync>;

/// Owns the Tokio runtime and the currently running adapter.
pub struct ConnectionController {
    runtime: tokio::runtime::Runtime,
    factory: SourceFactory,
    tasks: Vec<tokio::task::JoinHandle<()>>,
    rx: Option<EventReceiver>,
    username: Option<String>,
}

impl std::fmt::Debug for ConnectionController {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectionController")
            .field("username", &self.username)
            .field("tasks", &self.tasks.len())
            .finish()
    }
}

impl ConnectionController {
    /// Create a controller that uses `factory` to build adapters.
    ///
    /// # Errors
    ///
    /// Returns the Tokio runtime creation error when the runtime cannot start.
    pub fn new(factory: SourceFactory) -> std::io::Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            // The adapter is I/O bound and shallow; the default 2 MiB stacks
            // would reserve far more address space than it ever touches.
            .thread_stack_size(512 * 1024)
            .enable_all()
            .thread_name("live-chat-net")
            .build()?;
        Ok(Self {
            runtime,
            factory,
            tasks: Vec::new(),
            rx: None,
            username: None,
        })
    }

    /// `true` while an adapter is running.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        self.rx.is_some()
    }

    /// Username of the running connection.
    #[must_use]
    pub fn username(&self) -> Option<&str> {
        self.username.as_deref()
    }

    /// Start streaming `username`, replacing any running connection.
    pub fn connect(&mut self, ctx: &egui::Context, username: &str) {
        self.disconnect();

        let (source_tx, mut source_rx) = tokio::sync::mpsc::unbounded_channel();
        let (ui_tx, ui_rx) = tokio::sync::mpsc::unbounded_channel();

        let repaint_ctx = ctx.clone();
        let forwarder = self.runtime.spawn(async move {
            while let Some(event) = source_rx.recv().await {
                if ui_tx.send(event).is_err() {
                    break;
                }
                repaint_ctx.request_repaint();
            }
        });

        let source = (self.factory)();
        let name = username.to_owned();
        let runner = self.runtime.spawn(async move {
            source.run(name, source_tx).await;
        });

        self.tasks = vec![forwarder, runner];
        self.rx = Some(ui_rx);
        self.username = Some(username.to_owned());
    }

    /// Restart the adapter for the username that is already connected.
    ///
    /// Returns `false` when nothing was connected. The username is moved out
    /// and handed straight back to [`Self::connect`], so a refresh does not
    /// allocate a copy of it.
    pub fn reconnect(&mut self, ctx: &egui::Context) -> bool {
        let Some(username) = self.username.take() else {
            return false;
        };
        self.connect(ctx, &username);
        true
    }

    /// Stop the running connection, if any.
    pub fn disconnect(&mut self) {
        for task in self.tasks.drain(..) {
            task.abort();
        }
        self.rx = None;
        self.username = None;
    }

    /// Apply every queued event to `state`.
    ///
    /// Returns the number of applied events.
    pub fn drain_into(&mut self, state: &mut SessionState) -> usize {
        let Some(rx) = self.rx.as_mut() else {
            return 0;
        };
        let mut applied = 0;
        while let Ok(event) = rx.try_recv() {
            state.apply(event);
            applied += 1;
        }
        applied
    }
}

impl Drop for ConnectionController {
    fn drop(&mut self) {
        self.disconnect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use live_chat_core::model::{ConnectionState, User};
    use live_chat_core::source::{EventSender, SourceEvent};

    struct ScriptedSource {
        events: Vec<SourceEvent>,
    }

    #[async_trait]
    impl ChatSource for ScriptedSource {
        fn name(&self) -> &'static str {
            "scripted"
        }

        async fn run(self: Box<Self>, _username: String, tx: EventSender) {
            for event in self.events {
                if tx.send(event).is_err() {
                    return;
                }
            }
        }
    }

    fn controller(events: Vec<SourceEvent>) -> ConnectionController {
        let factory: SourceFactory = Arc::new(move || {
            Box::new(ScriptedSource {
                events: events.clone(),
            }) as Box<dyn ChatSource>
        });
        ConnectionController::new(factory).expect("runtime")
    }

    #[test]
    fn events_reach_the_session_state() {
        let ctx = egui::Context::default();
        let mut controller = controller(vec![
            SourceEvent::Connection(ConnectionState::Live),
            SourceEvent::Chat {
                user: User::new("1", "Nick", "nick", None),
                text: "hi".to_owned(),
            },
            SourceEvent::Viewers(42),
        ]);

        controller.connect(&ctx, "someone");
        assert!(controller.is_connected());
        assert_eq!(controller.username(), Some("someone"));

        let mut state = SessionState::default();
        // Give the runtime a moment to forward the events.
        for _ in 0..100 {
            controller.drain_into(&mut state);
            if state.stats().viewers == 42 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        assert_eq!(state.stats().viewers, 42);
        assert_eq!(state.feed().len(), 1);
        assert_eq!(state.connection(), &ConnectionState::Live);
    }

    #[test]
    fn disconnect_stops_the_connection() {
        let ctx = egui::Context::default();
        let mut controller = controller(vec![SourceEvent::Viewers(1)]);
        controller.connect(&ctx, "someone");
        controller.disconnect();
        assert!(!controller.is_connected());
        assert_eq!(controller.username(), None);
    }
}
