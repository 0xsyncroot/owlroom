//! The seam between the WSS transport and whatever actually serves requests.
//!
//! The standalone `owlroom-server` binary serves requests from its own
//! [`ServerState`] via [`crate::handler`]. The desktop app's "Share this
//! machine" runs the same transport in-process but implements [`RpcHost`]
//! on top of its own command core, so remote clients drive exactly the same
//! agent sessions the local window shows.

use std::sync::Arc;

use owlroom::claude_sessions::team::Personal;
use owlroom::claude_sessions::{OutSink, Viewer};
use owlroom::model::Person;
use owlroom::rpc::RpcError;
use tokio::sync::broadcast;

use crate::ws::ServerState;

/// Serves JSON-RPC requests and publishes server-pushed events for the WSS
/// transport.
// `async_trait` adds `#[must_use]` to the boxed futures it generates, which
// newer clippy flags as `double_must_use`; nothing to fix in our code.
#[allow(clippy::double_must_use)]
#[async_trait::async_trait]
pub trait RpcHost: Send + Sync + 'static {
    /// Handle one request. `Err` becomes a JSON-RPC error response.
    async fn dispatch(
        &self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, String>;

    /// As [`Self::dispatch`], with an error that can carry structured
    /// `data` (the desktop's factory methods return `{code, message}`
    /// there). The transport calls this one; the default wraps
    /// [`Self::dispatch`]'s message with no `data`.
    async fn dispatch_rpc(
        &self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, RpcError> {
        self.dispatch(method, params).await.map_err(rpc_error)
    }

    /// As [`Self::dispatch_rpc`], for the methods that act in a person's name
    /// (`send_chat_message`, `steer_queued_chat_message`). `sender` comes from
    /// the authenticated connection.
    async fn dispatch_as(
        &self,
        method: &str,
        params: serde_json::Value,
        _sender: Viewer,
    ) -> Result<serde_json::Value, RpcError> {
        self.dispatch_rpc(method, params).await
    }

    /// Handle a Claude session method for one connection. `viewer` comes from
    /// the authenticated connection, never from `params`.
    async fn claude_call(
        &self,
        method: &str,
        _params: serde_json::Value,
        _viewer: Viewer,
        _out: OutSink,
    ) -> Result<serde_json::Value, RpcError> {
        Err(rpc_error(format!("Unknown method: {method}")))
    }

    /// Somebody connected. Returns them as others see them.
    fn viewer_joined(&self, viewer: Viewer) -> Viewer {
        viewer
    }

    /// The connection of this viewer is gone.
    async fn viewer_left(&self, _viewer_id: &str) {}

    /// A machine gave up its own pairing ([`Viewer::pairing`]).
    async fn pairing_removed(&self, _pairing: &str) {}

    /// Whoever came through this pairing disconnected on purpose.
    fn person_left(&self, _pairing: &str) {}

    /// Whoever came through this pairing is called so from now on. Returns
    /// what the others see.
    fn person_renamed(&self, _pairing: &str, _now: &Person) -> Option<Person> {
        None
    }

    /// The person of this connection left their computer alone, or is back.
    fn person_idle(&self, _viewer_id: &str, _is_idle: bool) {}

    /// The server begins: these joined earlier and may come back, each with
    /// the time (RFC 3339) they were seen last.
    fn expect_people(&self, _people: Vec<(Viewer, String)>) {}

    /// The server has ended, and every connection with it.
    fn room_closed(&self) {}

    /// What of an event is for this connection. It must return quickly.
    fn personal(&self, _viewer: &Viewer, _event: &serde_json::Value) -> Personal {
        Personal::AsItIs
    }

    /// Events for people, which [`Self::subscribe`] doesn't have.
    fn team_events(&self) -> Option<broadcast::Receiver<serde_json::Value>> {
        None
    }

    /// Subscribe to `{"event", "payload"}` envelopes to push to a client.
    fn subscribe(&self) -> broadcast::Receiver<serde_json::Value>;
}

fn rpc_error(message: String) -> RpcError {
    RpcError {
        code: -1,
        message,
        data: None,
    }
}

/// [`RpcHost`] backed by the server's own state and handlers.
pub struct StandaloneHost {
    pub state: Arc<ServerState>,
}

#[async_trait::async_trait]
impl RpcHost for StandaloneHost {
    async fn dispatch(
        &self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        crate::handler::dispatch(&self.state, method, params).await
    }

    async fn dispatch_as(
        &self,
        method: &str,
        params: serde_json::Value,
        sender: Viewer,
    ) -> Result<serde_json::Value, RpcError> {
        crate::handler::dispatch_as(&self.state, method, params, sender)
            .await
            .map_err(rpc_error)
    }

    async fn claude_call(
        &self,
        method: &str,
        params: serde_json::Value,
        viewer: Viewer,
        out: OutSink,
    ) -> Result<serde_json::Value, RpcError> {
        crate::claude_host::sessions(&self.state)
            .rpc(method, &params, &viewer, &out, true)
            .await
            .unwrap_or_else(|| Err(format!("Unknown method: {method}")))
            .map_err(rpc_error)
    }

    async fn viewer_left(&self, viewer_id: &str) {
        self.state.claude.sessions().viewer_left(viewer_id);
    }

    fn viewer_joined(&self, viewer: Viewer) -> Viewer {
        self.state.claude.sessions().viewer_joined(viewer)
    }

    async fn pairing_removed(&self, pairing: &str) {
        self.person_left(pairing);
    }

    fn person_left(&self, pairing: &str) {
        self.state.claude.sessions().left_for_good(pairing);
    }

    fn expect_people(&self, people: Vec<(Viewer, String)>) {
        self.state.claude.sessions().expect_people(people);
    }

    fn person_renamed(&self, pairing: &str, now: &Person) -> Option<Person> {
        self.state.claude.sessions().person_renamed(pairing, now)
    }

    fn person_idle(&self, viewer_id: &str, is_idle: bool) {
        self.state.claude.sessions().person_idle(viewer_id, is_idle);
    }

    fn room_closed(&self) {
        self.state.claude.sessions().room_closed();
    }

    fn personal(&self, viewer: &Viewer, event: &serde_json::Value) -> Personal {
        self.state.claude.sessions().personal(viewer, event)
    }

    fn team_events(&self) -> Option<broadcast::Receiver<serde_json::Value>> {
        Some(self.state.claude.sessions().team_events())
    }

    fn subscribe(&self) -> broadcast::Receiver<serde_json::Value> {
        self.state.events.subscribe()
    }
}
