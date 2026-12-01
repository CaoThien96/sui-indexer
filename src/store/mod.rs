use serde::{Deserialize, Serialize};

/// Public-node compatible event cursor (`EventID`): pagination key for `suix_queryEvents`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct EventCursor {
    #[serde(rename = "txDigest")]
    pub tx_digest: String,
    #[serde(rename = "eventSeq")]
    pub event_seq: String,
}

/// Minimal persisted event row for allowlisted Move events.
/// Schema expands in BUILD (indexes for type + cursor order); keep illegal states out of this type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredEvent {
    pub cursor: EventCursor,
    #[serde(rename = "type")]
    pub event_type: String,
    #[serde(rename = "packageId")]
    pub package_id: String,
    #[serde(rename = "transactionModule")]
    pub transaction_module: String,
    pub sender: String,
    #[serde(rename = "timestampMs")]
    pub timestamp_ms: Option<String>,
    pub bcs: String,
    #[serde(rename = "parsedJson")]
    pub parsed_json: serde_json::Value,
    pub checkpoint: u64,
}
