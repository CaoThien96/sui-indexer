use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::allowlist::EventAllowlist;
use crate::rpc::{handle_query_events, QueryEventsError, QueryEventsParams};
use crate::store::EventStore;

pub struct AppState {
    pub store: Arc<dyn EventStore>,
    pub allowlist: EventAllowlist,
}

#[derive(Debug, Deserialize)]
struct JsonRpcRequest {
    jsonrpc: String,
    id: Value,
    method: String,
    params: Option<Value>,
}

#[derive(Debug, Serialize)]
struct JsonRpcResponse {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<Value>,
}

pub async fn serve(addr: SocketAddr, state: AppState) -> anyhow::Result<()> {
    let app = Router::new()
        .route("/", post(json_rpc))
        .route("/rpc", post(json_rpc))
        .with_state(Arc::new(state));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!("suix_queryEvents JSON-RPC listening on {addr}");
    axum::serve(listener, app).await?;
    Ok(())
}

async fn json_rpc(
    State(state): State<Arc<AppState>>,
    Json(req): Json<JsonRpcRequest>,
) -> Json<JsonRpcResponse> {
    if req.jsonrpc != "2.0" {
        return Json(JsonRpcResponse {
            jsonrpc: "2.0",
            id: req.id,
            result: None,
            error: Some(json!({"code": -32600, "message": "invalid jsonrpc version"})),
        });
    }

    if req.method != "suix_queryEvents" {
        return Json(JsonRpcResponse {
            jsonrpc: "2.0",
            id: req.id,
            result: None,
            error: Some(json!({
                "code": -32601,
                "message": "method/filter not supported in v1"
            })),
        });
    }

    let params = match parse_params(req.params) {
        Ok(p) => p,
        Err(msg) => {
            return Json(JsonRpcResponse {
                jsonrpc: "2.0",
                id: req.id,
                result: None,
                error: Some(json!({"code": -32602, "message": msg})),
            });
        }
    };

    match handle_query_events(state.store.as_ref(), &state.allowlist, &params).await {
        Ok(page) => Json(JsonRpcResponse {
            jsonrpc: "2.0",
            id: req.id,
            result: Some(serde_json::to_value(page).unwrap_or(Value::Null)),
            error: None,
        }),
        Err(QueryEventsError::UnsupportedFilter) => Json(JsonRpcResponse {
            jsonrpc: "2.0",
            id: req.id,
            result: None,
            error: Some(json!({
                "code": -32602,
                "message": "method/filter not supported in v1"
            })),
        }),
        Err(QueryEventsError::Store(e)) => Json(JsonRpcResponse {
            jsonrpc: "2.0",
            id: req.id,
            result: None,
            error: Some(json!({"code": -32000, "message": e.to_string()})),
        }),
    }
}

fn parse_params(params: Option<Value>) -> Result<QueryEventsParams, String> {
    let Some(Value::Array(arr)) = params else {
        return Err("params must be an array".into());
    };
    let query = arr
        .first()
        .cloned()
        .ok_or_else(|| "missing query".to_string())?;
    let cursor = arr.get(1).and_then(|v| {
        if v.is_null() {
            None
        } else {
            serde_json::from_value(v.clone()).ok()
        }
    });
    let limit = arr.get(2).and_then(|v| v.as_u64()).map(|n| n as u32);
    let descending_order = arr.get(3).and_then(|v| v.as_bool());
    Ok(QueryEventsParams {
        query,
        cursor,
        limit,
        descending_order,
    })
}
