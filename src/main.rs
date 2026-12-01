use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use clap::Parser;
use sui_indexer::allowlist::EventAllowlist;
use sui_indexer::ingest::{commit_checkpoint, CheckpointFixture};
use sui_indexer::rpc::{serve, AppState};
use sui_indexer::store::{ClickHouseStore, EventStore, MemoryEventStore};

#[derive(Debug, Parser)]
#[command(name = "sui-indexer", about = "Selective Sui Move-event indexer")]
struct Args {
    /// Path to allowlist JSON (`{"move_event_types":[...]}`).
    #[arg(long, env = "ALLOWLIST_PATH", default_value = "config/allowlist.example.json")]
    allowlist: PathBuf,

    /// ClickHouse HTTP URL. When unset, uses in-memory store (dev/Proof).
    #[arg(long, env = "CLICKHOUSE_URL")]
    clickhouse_url: Option<String>,

    /// JSON-RPC listen address.
    #[arg(long, env = "RPC_LISTEN", default_value = "127.0.0.1:9001")]
    rpc_listen: SocketAddr,

    /// Optional checkpoint fixture JSON to ingest once before serving RPC.
    #[arg(long)]
    ingest_fixture: Option<PathBuf>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let args = Args::parse();
    let allowlist = EventAllowlist::load_from_path(&args.allowlist)?;
    tracing::info!(
        allowlist_size = allowlist.move_event_types.len(),
        "loaded allowlist"
    );

    let store: Arc<dyn EventStore> = if let Some(url) = args.clickhouse_url.as_deref() {
        let ch = ClickHouseStore::from_url_str(url)?;
        ch.create_tables_if_not_exists().await?;
        tracing::info!(%url, "using ClickHouse store");
        Arc::new(ch)
    } else {
        tracing::warn!("CLICKHOUSE_URL unset; using MemoryEventStore");
        Arc::new(MemoryEventStore::new())
    };

    if let Some(path) = args.ingest_fixture.as_ref() {
        let raw = std::fs::read_to_string(path)?;
        let fixture: CheckpointFixture = serde_json::from_str(&raw)?;
        let n = commit_checkpoint(store.as_ref(), &allowlist, &fixture).await?;
        tracing::info!(inserted = n, checkpoint = fixture.checkpoint, "ingested fixture");
    }

    serve(
        args.rpc_listen,
        AppState {
            store,
            allowlist,
        },
    )
    .await
}
