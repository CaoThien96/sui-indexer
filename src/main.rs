use sui_indexer::EventAllowlist;

fn main() {
    let allowlist = EventAllowlist::empty();
    println!(
        "sui-indexer scaffold: allowlist size {}",
        allowlist.move_event_types.len()
    );
    println!("Wire ingest + suix_queryEvents in BUILD per intent/replace-graphql-events/plan.md");
}
