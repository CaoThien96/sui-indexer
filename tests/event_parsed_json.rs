//! Regression: framework ingest decodes real event BCS into full-node `parsedJson`.
//!
//! Fixtures are real Mainnet data: the Cetus `pool` package object, one
//! `pool::SwapEvent` payload, and the JSON a full node returns for that event
//! (captured through GraphQL `Event.contents.json` for tx
//! `4iJGVwkfFTC39JaxpLQBDHyQZYJNyeccRShR72KUzyJg`, event seq 11).
#![cfg(feature = "framework")]

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use move_core_types::account_address::AccountAddress;
use move_core_types::language_storage::StructTag;
use sui_indexer::ingest::event_parser::EventJsonParser;
use sui_package_resolver::{Package, PackageStore};
use sui_types::object::Object;

const SWAP_EVENT_TYPE: &str =
    "0x1eabed72c53feb3805120a081dc15963c204dc8d091542592abaf7a35689b2fb::pool::SwapEvent";
const CETUS_POOL_PACKAGE: &str =
    "0x1eabed72c53feb3805120a081dc15963c204dc8d091542592abaf7a35689b2fb";
const SUI_FRAMEWORK_PACKAGE: &str =
    "0x0000000000000000000000000000000000000000000000000000000000000002";

struct FixtureStore(HashMap<AccountAddress, Arc<Package>>);

#[async_trait]
impl PackageStore for FixtureStore {
    async fn fetch(&self, id: AccountAddress) -> sui_package_resolver::Result<Arc<Package>> {
        self.0
            .get(&id)
            .cloned()
            .ok_or(sui_package_resolver::error::Error::PackageNotFound(id))
    }
}

fn fixture_package(bytes: &[u8]) -> Arc<Package> {
    let object: Object = bcs::from_bytes(bytes).unwrap();
    let package = object.data.try_as_package().expect("package object");
    Arc::new(Package::read_from_package(package).unwrap())
}

fn parser() -> EventJsonParser<FixtureStore> {
    let mut packages = HashMap::new();
    for (address, bytes) in [
        (
            CETUS_POOL_PACKAGE,
            include_bytes!("fixtures/swapevent/cetus_pool_package.bcs").as_slice(),
        ),
        (
            SUI_FRAMEWORK_PACKAGE,
            include_bytes!("fixtures/swapevent/sui_framework_package.bcs").as_slice(),
        ),
    ] {
        packages.insert(address.parse().unwrap(), fixture_package(bytes));
    }
    EventJsonParser::with_store(FixtureStore(packages))
}

#[tokio::test]
async fn real_swap_event_decodes_to_full_node_parsed_json() {
    let type_: StructTag = SWAP_EVENT_TYPE.parse().unwrap();
    let contents = include_bytes!("fixtures/swapevent/swap_event.bcs");
    let expected: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/swapevent/swap_event.json")).unwrap();

    let parsed = parser()
        .parsed_json_from_parts(&type_, contents)
        .await
        .expect("decoded parsedJson");

    assert_eq!(parsed, expected);
    let fields = parsed.as_object().expect("object");
    assert_eq!(fields.len(), 12, "every SwapEvent field is present");
    assert_eq!(fields["pool"], expected["pool"]);
    assert_eq!(fields["amount_in"], "1495451889");
}

#[test]
fn invalid_grpc_url_error_does_not_echo_the_url() {
    let url = "not-a-valid-uri token-super-secret-123";
    let error = EventJsonParser::new(url)
        .err()
        .expect("invalid ledger gRPC URL must fail");
    let message = error.to_string();
    assert!(
        !message.contains("token-super-secret-123") && !message.contains("not-a-valid-uri"),
        "error must not echo the URL or its secrets: {message}"
    );
}

#[tokio::test]
async fn unknown_type_is_an_error_not_empty_json() {
    let type_: StructTag = "0x2::not_a_module::NotAnEvent".parse().unwrap();
    let result = parser().parsed_json_from_parts(&type_, &[]).await;
    assert!(
        result.is_err(),
        "unresolvable layout must fail, not return {{}}"
    );
}

#[tokio::test]
async fn truncated_bcs_is_an_error_not_partial_json() {
    let type_: StructTag = SWAP_EVENT_TYPE.parse().unwrap();
    let truncated = &include_bytes!("fixtures/swapevent/swap_event.bcs")[..8];
    let result = parser().parsed_json_from_parts(&type_, truncated).await;
    assert!(
        result.is_err(),
        "short BCS must fail, not insert a partial payload"
    );
}
