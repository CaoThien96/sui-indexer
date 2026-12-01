//! Scaffold for cursor-parity proofs. BUILD fills fixtures comparing our page to public-node pages.
use sui_indexer::rpc::QueryEventsPage;

#[test]
fn scaffold_empty_page_stable() {
    let page = QueryEventsPage::empty();
    assert_eq!(page, QueryEventsPage::empty());
}
