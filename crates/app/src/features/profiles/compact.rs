//! Whether the profile list draws compact one-line rows, saved in the app's
//! `settings.json` as `profilesCompact`; a missing or invalid value keeps the
//! default two-line rows.

use std::path::Path;

use crate::shared::themes;

/// The key in the app's `settings.json`.
const COMPACT_KEY: &str = "profilesCompact";

/// The saved choice; the default (two-line rows) when missing or invalid.
pub(super) fn read_compact(path: &Path) -> bool {
    themes::read_key(path, COMPACT_KEY)
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

pub(super) fn write_compact(path: &Path, compact: bool) -> std::io::Result<()> {
    themes::write_key(path, COMPACT_KEY, compact.into())
}
