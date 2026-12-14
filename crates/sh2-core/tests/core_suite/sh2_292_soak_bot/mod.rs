//! Retail-asset & deterministic combat integration test suite for `SH2-292`
//! (*Autonomous `.cld`-walking campaign soak bot & combat/collision softlock fuzzer*).

mod combat_and_maria_soak_test;
mod walking_bot_acts_test;

use sh2_assets::AssetPathResolver;

/// Resolves the retail asset directory or returns `None` when running in CI without retail files.
pub(super) fn retail_resolver_if_present(probe_rel_path: &str) -> Option<AssetPathResolver> {
    let resolver = AssetPathResolver::resolve();
    if resolver.resolve_file(probe_rel_path).is_some() {
        Some(resolver)
    } else {
        eprintln!("[SH2-292] Skipping retail test: '{probe_rel_path}' not present on disk");
        None
    }
}
