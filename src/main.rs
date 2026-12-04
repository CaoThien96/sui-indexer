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

    /// ClickHouse HTTP URL. When unset (non-framework), uses in-memory store.
    #[arg(long, env = "CLICKHOUSE_URL")]
    clickhouse_url: Option<String>,

    /// JSON-RPC listen address.
    #[arg(long, env = "RPC_LISTEN", default_value = "127.0.0.1:9001")]
    rpc_listen: SocketAddr,

    /// Optional checkpoint fixture JSON to ingest once before serving RPC.
    #[arg(long)]
    ingest_fixture: Option<PathBuf>,

    /// Remote checkpoint store URL for Mysten sequential Indexer (framework feature).
    #[arg(long, env = "SUI_CHECKPOINT_URL")]
    checkpoint_url: Option<String>,

    /// Ledger gRPC URL for resolving Move package layouts into parsedJson (framework feature).
    #[arg(long, env = "SUI_GRPC_URL")]
    grpc_url: Option<String>,

    /// Run Mysten sequential Indexer + ClickHouse BYOS (requires `--features framework` build).
    #[arg(long, default_value_t = false)]
    framework_ingest: bool,

    /// First checkpoint for the Mysten sequential Indexer when no watermark exists
    /// (framework ingest only; `IndexerArgs::first_checkpoint`).
    #[arg(long, env = "SUI_FIRST_CHECKPOINT")]
    first_checkpoint: Option<u64>,

    /// Last checkpoint (inclusive) for the Mysten sequential Indexer; default keeps polling
    /// (framework ingest only; `IndexerArgs::last_checkpoint`).
    #[arg(long, env = "SUI_LAST_CHECKPOINT")]
    last_checkpoint: Option<u64>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let args = Args::parse();

    if !args.framework_ingest
        && (args.first_checkpoint.is_some()
            || args.last_checkpoint.is_some()
            || args.grpc_url.is_some())
    {
        anyhow::bail!(
            "--first-checkpoint / --last-checkpoint / --grpc-url require --framework-ingest"
        );
    }

    if args.framework_ingest {
        #[cfg(feature = "framework")]
        {
            return run_framework(args).await;
        }
        #[cfg(not(feature = "framework"))]
        {
            anyhow::bail!(
                "--framework-ingest requires a binary built with `--features framework` \
                 (source gnu-aarch64/activate.sh first on OpenBot hosts)"
            );
        }
    }

    run_rpc_only(args).await
}

async fn run_rpc_only(args: Args) -> anyhow::Result<()> {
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

#[cfg(feature = "framework")]
async fn run_framework(args: Args) -> anyhow::Result<()> {
    use sui_indexer::ingest::event_parser::EventJsonParser;
    use sui_indexer::ingest::framework_handler::AllowlistedEventsHandler;
    use sui_indexer_alt_framework::ingestion::{ClientArgs, IngestionConfig};
    use sui_indexer_alt_framework::pipeline::sequential::SequentialConfig;
    use sui_indexer_alt_framework::service::Error as IndexerServiceError;
    use sui_indexer_alt_framework::{Indexer, IndexerArgs};
    use url::Url;

    let _ = rustls::crypto::ring::default_provider().install_default();

    let allowlist = EventAllowlist::load_from_path(&args.allowlist)?;
    let ch_url = args
        .clickhouse_url
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("CLICKHOUSE_URL required with --framework-ingest"))?;
    let checkpoint_url = args.checkpoint_url.as_deref().ok_or_else(|| {
        anyhow::anyhow!("SUI_CHECKPOINT_URL / --checkpoint-url required with --framework-ingest")
    })?;
    let grpc_url = args.grpc_url.as_deref().ok_or_else(|| {
        anyhow::anyhow!(
            "SUI_GRPC_URL / --grpc-url required with --framework-ingest (parsedJson layout resolution)"
        )
    })?;

    let store = ClickHouseStore::from_url_str(ch_url)?;
    store.create_tables_if_not_exists().await?;

    let mut client_args = ClientArgs::default();
    client_args.ingestion.remote_store_url = Some(Url::parse(checkpoint_url)?);

    let mut indexer = Indexer::new(
        store.clone(),
        IndexerArgs {
            first_checkpoint: args.first_checkpoint,
            last_checkpoint: args.last_checkpoint,
            ..Default::default()
        },
        client_args,
        IngestionConfig::default(),
        None,
        &Default::default(),
    )
    .await?;

    indexer
        .sequential_pipeline(
            AllowlistedEventsHandler::new(
                allowlist.clone(),
                Arc::new(EventJsonParser::new(grpc_url)?),
            ),
            SequentialConfig::default(),
        )
        .await?;

    tracing::info!("starting Mysten sequential Indexer + ClickHouse BYOS");
    let service = indexer.run().await?;

    let rpc_store: Arc<dyn EventStore> = Arc::new(store);
    let rpc = serve(
        args.rpc_listen,
        AppState {
            store: rpc_store,
            allowlist,
        },
    );

    tokio::select! {
        r = service.main() => {
            match r {
                Ok(()) | Err(IndexerServiceError::Terminated) => Ok(()),
                Err(IndexerServiceError::Aborted) => {
                    anyhow::bail!("Indexer aborted due to an unexpected error")
                }
                Err(IndexerServiceError::Task(e)) => anyhow::bail!(e),
            }
        }
        r = rpc => r,
    }
}
