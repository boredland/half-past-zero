//! Makes the random maps whose fingerprints are written down, and panics if one differs. Built for the
//! browser's target it says whether that makes the same maps as every other machine:
//!
//!   cargo build --release -p g2-maps --example random_known --target wasm32-unknown-unknown
//!   node crates/g2-maps/examples/random_known.mjs target/wasm32-unknown-unknown/release/examples/random_known.wasm

fn main() {
    g2_maps::random::check_known().unwrap();
}
