//! Decode allowlisted event BCS into public-node `parsedJson`.
//!
//! Layouts come from Move packages fetched over the ledger gRPC service and cached per
//! package address. Decoding uses Mysten's own `Event::move_event_to_move_value` and
//! `type_and_fields_from_move_event_data`, so the JSON shape matches a full node.
#![cfg(feature = "framework")]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use anyhow::Context;
use async_trait::async_trait;
use move_core_types::account_address::AccountAddress;
use move_core_types::language_storage::StructTag;
use sui_indexer_alt_framework::types::event::Event;
use sui_json_rpc_types::type_and_fields_from_move_event_data;
use sui_package_resolver::{Package, PackageStore, Resolver};
use sui_rpc::field::FieldMaskUtil;
use sui_rpc::proto::sui::rpc::v2 as proto;
use sui_types::base_types::ObjectID;
use sui_types::object::Object;

use prost_types::FieldMask;

/// Package store backed by `LedgerService.BatchGetObjects`, with a per-address cache.
pub struct GrpcPackageStore {
    client: sui_rpc::Client,
    cache: Mutex<HashMap<AccountAddress, Arc<Package>>>,
}

impl GrpcPackageStore {
    pub fn new(grpc_url: &str) -> anyhow::Result<Self> {
        let client = sui_rpc::Client::new(grpc_url)
            .map_err(|status| anyhow::anyhow!("invalid ledger gRPC URL {grpc_url}: {status}"))?;
        Ok(Self {
            client,
            cache: Mutex::new(HashMap::new()),
        })
    }

    async fn fetch_package(&self, id: AccountAddress) -> anyhow::Result<Arc<Package>> {
        let mut request = proto::BatchGetObjectsRequest::default();
        request.requests = vec![proto::GetObjectRequest::new(&ObjectID::from(id).into())];
        request.read_mask = Some(FieldMask::from_paths(["bcs"]));

        let response = self
            .client
            .clone()
            .ledger_client()
            .batch_get_objects(request)
            .await
            .with_context(|| format!("BatchGetObjects for package {id}"))?
            .into_inner();

        let object = response
            .objects
            .into_iter()
            .next()
            .ok_or_else(|| anyhow::anyhow!("no object returned for package {id}"))?
            .to_result()
            .map_err(|status| {
                anyhow::anyhow!(
                    "ledger gRPC error for package {id}: {:?} {}",
                    status.code,
                    status.message
                )
            })?;

        let bytes = object
            .bcs
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("ledger gRPC returned no BCS for package {id}"))?;
        let object: Object = bytes
            .deserialize()
            .with_context(|| format!("deserializing package object {id}"))?;
        let package = object
            .data
            .try_as_package()
            .ok_or_else(|| anyhow::anyhow!("object {id} is not a Move package"))?;
        Ok(Arc::new(Package::read_from_package(package)?))
    }
}

#[async_trait]
impl PackageStore for GrpcPackageStore {
    async fn fetch(&self, id: AccountAddress) -> sui_package_resolver::Result<Arc<Package>> {
        if let Some(package) = self.cache.lock().unwrap().get(&id).cloned() {
            return Ok(package);
        }
        let package = self.fetch_package(id).await.map_err(|error| {
            sui_package_resolver::error::Error::Store {
                store: "sui ledger gRPC",
                error: error.to_string(),
            }
        })?;
        self.cache.lock().unwrap().insert(id, package.clone());
        Ok(package)
    }
}

/// Renders an event's BCS payload with the layout resolved from its on-chain package.
pub struct EventJsonParser<S = GrpcPackageStore> {
    resolver: Resolver<S>,
}

impl EventJsonParser<GrpcPackageStore> {
    pub fn new(grpc_url: &str) -> anyhow::Result<Self> {
        Ok(Self::with_store(GrpcPackageStore::new(grpc_url)?))
    }
}

impl<S: PackageStore> EventJsonParser<S> {
    pub fn with_store(store: S) -> Self {
        Self {
            resolver: Resolver::new(store),
        }
    }

    pub async fn parsed_json(&self, event: &Event) -> anyhow::Result<serde_json::Value> {
        self.parsed_json_from_parts(&event.type_, &event.contents)
            .await
    }

    pub async fn parsed_json_from_parts(
        &self,
        type_: &StructTag,
        contents: &[u8],
    ) -> anyhow::Result<serde_json::Value> {
        let layout = self
            .resolver
            .datatype_layout(type_)
            .await
            .with_context(|| format!("resolving layout for {type_}"))?;
        let move_value = Event::move_event_to_move_value(contents, layout)
            .with_context(|| format!("decoding BCS for {type_}"))?;
        let (_type, parsed_json) = type_and_fields_from_move_event_data(move_value)
            .with_context(|| format!("rendering JSON for {type_}"))?;
        Ok(parsed_json)
    }
}
