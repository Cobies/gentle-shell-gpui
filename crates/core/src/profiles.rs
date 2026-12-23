//! Agent-model profiles: the pure half of the native `/gentle:profiles`
//! screen. Profiles are named routing snapshots in `profiles.json`; this
//! module normalizes, edits and serializes them, reads agent frontmatter and
//! repository pins, and words what the screen notes. Reading and writing the
//! files, discovering agents and applying a profile stay in the app.
//! Semantics follow gentle-pi `lib/agent-profiles.ts`,
//! `lib/model-routing-authority.ts` and `lib/agent-profile-pin.ts`.

use serde_json::{Map, Value};

mod accounts;
mod agents;
mod pins;
mod routing;
mod store;

pub use accounts::{
    AccountsProblem, CLAUDE_ACCOUNTS_FILE, ClaudeAccounts, DEFAULT_ACCOUNT, parse_claude_accounts,
};
pub use agents::{
    AgentEntry, AgentSource, CORE_AGENTS, assignment_names, assignment_names_of,
    entry_from_model_profile, model_profile_for, order_agent_names, parse_agent_name,
    read_frontmatter_routing, reported_assignment_names, unmatched_notes,
    update_frontmatter_routing, with_omitted_cleared,
};
pub use pins::{PinEval, PinRead, PinStatus, evaluate_pin, parse_pin, pin_notes, serialize_pin};
pub use routing::{
    ModelChoice, ORCHESTRATOR, RouteEntry, Routing, THINKING_LEVELS, clamp_level,
    format_model_price, format_selection, group_by_provider, is_review_role, is_thinking_level,
    normalize_entry, normalize_model_id, normalize_routing, normalized_json, parse_model_ref,
    sort_like_shell,
};
pub use store::{
    Drops, OrchestratorMode, PROFILE_EXPORT_FILE, ProfileExport, ProfilesFile, bootstrap_profiles,
    create_profile, delete_profile, duplicate_profile, is_valid_profile_name, parse_profile_export,
    parse_profiles, rename_profile, serialize_profile_export, serialize_profiles, set_active,
    set_controlled_engineering, set_orchestrator_mode, update_profile,
};

pub fn pretty(value: &Value) -> String {
    let mut text = serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".into());
    text.push('\n');
    text
}

/// Rebuild an object without `key`, keeping the order of the rest.
pub fn without_key(map: Map<String, Value>, key: &str) -> Map<String, Value> {
    map.into_iter().filter(|(k, _)| k != key).collect()
}

/// The indexes of the profiles whose name contains `query` (case-insensitive),
/// in their current order. An empty or blank query keeps every profile.
pub fn matching_profiles(profiles: &[(String, Routing)], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return (0..profiles.len()).collect();
    }
    profiles
        .iter()
        .enumerate()
        .filter(|(_, (name, _))| name.to_lowercase().contains(&query))
        .map(|(index, _)| index)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile_names(names: &[&str]) -> Vec<(String, Routing)> {
        names
            .iter()
            .map(|name| ((*name).to_string(), Routing::default()))
            .collect()
    }

    #[test]
    fn matching_profiles_filters_by_name_case_insensitively() {
        let profiles = profile_names(&["Work", "openai", "Review", "DEEP-work"]);
        // An empty query keeps all, in the current order.
        assert_eq!(matching_profiles(&profiles, ""), vec![0, 1, 2, 3]);
        assert_eq!(matching_profiles(&profiles, "  "), vec![0, 1, 2, 3]);
        // Case-insensitive substring match, original order kept.
        assert_eq!(matching_profiles(&profiles, "WORK"), vec![0, 3]);
        assert_eq!(matching_profiles(&profiles, "e"), vec![1, 2, 3]);
        // No match is empty; clearing restores every profile.
        assert!(matching_profiles(&profiles, "missing").is_empty());
        assert_eq!(matching_profiles(&profiles, ""), vec![0, 1, 2, 3]);
    }
}
