use anyhow::Result;
use cln_plugin::Plugin;
use cln_rpc::notifications::{
    ChannelStateChangedNotification, ForwardEventNotification, ForwardEventStatus,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::PluginState;

/// The `reason` label for a failed forward, or `None` if the event is not a
/// final failure. Counting only `local_failed` and `failed` (never `offered`)
/// counts each failed forward once. For `local_failed`, CLN's `failreason` is
/// the BOLT 4 `WIRE_*` name of the failure code.
pub fn forward_failure_reason(event: &ForwardEventNotification) -> Option<&str> {
    match event.status {
        ForwardEventStatus::LOCAL_FAILED => Some(event.failreason.as_deref().unwrap_or("unknown")),
        // Failed by a node further along the route; CLN gives no failreason.
        ForwardEventStatus::FAILED => Some("downstream"),
        ForwardEventStatus::OFFERED | ForwardEventStatus::SETTLED => None,
    }
}

#[derive(Deserialize)]
struct ForwardEventNotificationWrapper {
    forward_event: ForwardEventNotification,
}

#[derive(Deserialize)]
struct ChannelStateChangedWrapper {
    channel_state_changed: ChannelStateChangedNotification,
}

pub async fn on_channel_opened(plugin: Plugin<PluginState>, _v: Value) -> Result<()> {
    plugin.state().counters.on_channel_opened();
    Ok(())
}

pub async fn on_forward_event(plugin: Plugin<PluginState>, v: Value) -> Result<()> {
    let n: ForwardEventNotificationWrapper = serde_json::from_value(v)?;
    plugin.state().counters.on_forward_event(&n.forward_event);
    Ok(())
}

pub async fn hook_htlc_accepted(plugin: Plugin<PluginState>, _v: Value) -> Result<Value> {
    plugin.state().counters.on_htlc_accepted();
    // CLN hook - must return {"result": "continue"} or the HTLC will be rejected by the node
    Ok(json!({ "result": "continue" }))
}

pub async fn on_channel_state_changed(plugin: Plugin<PluginState>, v: Value) -> Result<()> {
    let n: ChannelStateChangedWrapper = serde_json::from_value(v)?;
    plugin
        .state()
        .counters
        .on_channel_state_changed(&n.channel_state_changed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(status: &str, failreason: Option<&str>) -> ForwardEventNotification {
        let mut v = json!({
            "payment_hash": "f5a6a059a25d1e329d9b094aeeec8c2191ca037d3f5b0662e21ae850debe8ea2",
            "in_channel": "103x1x0",
            "out_channel": "110x1x0",
            "in_msat": 100001001,
            "out_msat": 100000000,
            "status": status,
            "received_time": 1560696342.368,
        });
        if let Some(r) = failreason {
            v["failcode"] = json!(4103);
            v["failreason"] = json!(r);
        }
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn local_failed_with_failreason_uses_the_wire_name() {
        let e = event("local_failed", Some("WIRE_TEMPORARY_CHANNEL_FAILURE"));
        assert_eq!(
            forward_failure_reason(&e),
            Some("WIRE_TEMPORARY_CHANNEL_FAILURE")
        );
    }

    #[test]
    fn local_failed_without_failreason_is_unknown() {
        let e = event("local_failed", None);
        assert_eq!(forward_failure_reason(&e), Some("unknown"));
    }

    #[test]
    fn failed_downstream_is_downstream() {
        let e = event("failed", None);
        assert_eq!(forward_failure_reason(&e), Some("downstream"));
    }

    #[test]
    fn settled_and_offered_are_not_counted() {
        assert_eq!(forward_failure_reason(&event("settled", None)), None);
        assert_eq!(forward_failure_reason(&event("offered", None)), None);
    }
}
