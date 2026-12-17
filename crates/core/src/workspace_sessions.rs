//! Pure rules for named workspace sessions: validating a session name,
//! resolving the label a workspace belongs to, finding a session
//! case-insensitively, picking a fresh name nobody else uses, and filtering
//! the workspaces that belong to the active session.

/// The session every workspace belongs to when none was named.
pub const DEFAULT_SESSION: &str = "default";

/// A session name follows the workspace rule: non-empty, equal to its
/// trimmed form and free of control characters.
pub fn valid_name(name: &str) -> bool {
    !name.trim().is_empty() && name == name.trim() && !name.chars().any(char::is_control)
}

/// The trimmed session name, or [`DEFAULT_SESSION`] when it is absent or
/// blank.
pub fn label_or_default(name: Option<&str>) -> &str {
    match name.map(str::trim) {
        Some(name) if !name.is_empty() => name,
        _ => DEFAULT_SESSION,
    }
}

/// Index of the session matching `wanted`, case-insensitively after
/// trimming, or `None` when no session has that name.
pub fn find(sessions: &[String], wanted: &str) -> Option<usize> {
    let wanted = wanted.trim();
    sessions
        .iter()
        .position(|name| name.trim().eq_ignore_ascii_case(wanted))
}

/// Whether `name` is one of the hidden sessions (case-insensitive, trimmed).
pub fn is_hidden(hidden: &[String], name: &str) -> bool {
    hidden
        .iter()
        .any(|entry| entry.trim().eq_ignore_ascii_case(name.trim()))
}

/// The hidden list cleaned against the known sessions: canonical spelling,
/// each once, and never the shown session (the window always shows it).
pub fn normalize_hidden(hidden: &[String], sessions: &[String], current: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let current = current.trim();
    for raw in hidden {
        let name = raw.trim();
        if name.is_empty() || name.eq_ignore_ascii_case(current) {
            continue;
        }
        let Some(index) = find(sessions, name) else {
            continue;
        };
        let canonical = sessions[index].clone();
        if !is_hidden(&out, &canonical) {
            out.push(canonical);
        }
    }
    out
}

/// `wanted` trimmed, or `wanted 2`, `wanted 3`… when taken case-insensitively;
/// a blank `wanted` names it `session`.
pub fn unique_name(wanted: &str, existing: &[String]) -> String {
    let base = wanted.trim();
    let base = if base.is_empty() { "session" } else { base };
    let free = |name: &str| !existing.iter().any(|used| used.eq_ignore_ascii_case(name));
    if free(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base} {n}"))
        .find(|name| free(name))
        .expect("an unused name")
}

/// Indices of the workspaces belonging to `active`, in their stored order.
/// A workspace with no session or a blank one belongs to [`DEFAULT_SESSION`];
/// labels and `active` compare case-insensitively after trimming. Only the
/// session label is checked: the same folder may appear in two sessions.
pub fn session_indexes<'a>(
    sessions_of: impl Iterator<Item = Option<&'a str>>,
    active: &str,
) -> Vec<usize> {
    let active = label_or_default(Some(active));
    sessions_of
        .enumerate()
        .filter(|(_, session)| label_or_default(*session).eq_ignore_ascii_case(active))
        .map(|(index, _)| index)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_names_are_trimmed_non_empty_and_free_of_controls() {
        assert!(valid_name("default"));
        assert!(valid_name("work"));
        assert!(valid_name("proyecto español"));
        assert!(!valid_name(""));
        assert!(!valid_name("   "));
        assert!(!valid_name(" work"));
        assert!(!valid_name("work "));
        assert!(!valid_name("bad\nname"));
        assert!(!valid_name("bad\tname"));
        assert!(!valid_name("bad\u{7f}name"));
    }

    #[test]
    fn an_absent_or_blank_label_is_the_default_session() {
        assert_eq!(label_or_default(None), DEFAULT_SESSION);
        assert_eq!(label_or_default(Some("")), DEFAULT_SESSION);
        assert_eq!(label_or_default(Some("   ")), DEFAULT_SESSION);
        assert_eq!(label_or_default(Some(" work ")), "work");
        assert_eq!(label_or_default(Some("default")), "default");
    }

    #[test]
    fn find_matches_case_insensitively_after_trimming() {
        let sessions = vec![
            "Default".to_string(),
            "Work".to_string(),
            "personal".to_string(),
        ];
        assert_eq!(find(&sessions, "work"), Some(1));
        assert_eq!(find(&sessions, "  WORK  "), Some(1));
        assert_eq!(find(&sessions, "PERSONAL"), Some(2));
        assert_eq!(find(&sessions, "default"), Some(0));
        assert_eq!(find(&sessions, "missing"), None);
        assert_eq!(find(&sessions, "   "), None);
    }

    #[test]
    fn unique_name_appends_a_counter_until_the_name_is_free() {
        let existing = vec![
            "Default".to_string(),
            "app".to_string(),
            "app 2".to_string(),
        ];
        assert_eq!(unique_name("new", &existing), "new");
        assert_eq!(unique_name(" App ", &existing), "App 3");
        assert_eq!(unique_name("  ", &existing), "session");
        assert_eq!(unique_name("Default", &existing), "Default 2");
        assert_eq!(
            unique_name("work", &["WORK".to_string(), "work 2".to_string()]),
            "work 3"
        );
        assert_eq!(unique_name("fresh", &[]), "fresh");
    }

    #[test]
    fn session_indexes_filters_by_active_session_in_stored_order() {
        let labels = [
            None,
            Some("work"),
            Some("Default"),
            Some(" Work "),
            Some("  "),
            Some("personal"),
            Some(""),
        ];
        let indexes = |active: &str| session_indexes(labels.iter().copied(), active);
        assert_eq!(indexes("work"), vec![1, 3]);
        assert_eq!(indexes("WORK"), vec![1, 3]);
        assert_eq!(indexes("default"), vec![0, 2, 4, 6]);
        assert_eq!(indexes(""), vec![0, 2, 4, 6]);
        assert_eq!(indexes("personal"), vec![5]);
        assert_eq!(indexes("missing"), Vec::<usize>::new());
        assert_eq!(
            session_indexes(std::iter::empty(), "default"),
            Vec::<usize>::new()
        );
    }

    #[test]
    fn hidden_sessions_keep_known_names_once_never_the_current() {
        let sessions: Vec<String> = ["default", "work", "personal"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let hidden: Vec<String> = ["WORK", "default", "ghost", "work", " personal ", ""]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            normalize_hidden(&hidden, &sessions, "default"),
            vec!["work".to_string(), "personal".to_string()]
        );
        assert!(is_hidden(&hidden, "Work"));
        assert!(!is_hidden(&hidden, "other"));
        assert!(!normalize_hidden(&hidden, &sessions, "WORK").contains(&"work".to_string()));
    }

    #[test]
    fn the_same_folder_may_appear_in_two_sessions() {
        // The helper only filters by session label: two workspaces with the
        // same folder but different sessions never mix.
        let sessions = [
            Some("work"),
            Some("personal"),
            Some("work"),
            Some("personal"),
        ];
        assert_eq!(
            session_indexes(sessions.iter().copied(), "work"),
            vec![0, 2]
        );
        assert_eq!(
            session_indexes(sessions.iter().copied(), "personal"),
            vec![1, 3]
        );
    }
}
