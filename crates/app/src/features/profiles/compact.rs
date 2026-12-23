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

/// Toggles the density from `current`, saving the new one with `save`: the
/// new density when it was saved, else `current` (the one still on disk)
/// with the error, so the view never shows a choice that wasn't kept.
pub(super) fn save_toggle(
    current: bool,
    save: impl FnOnce(bool) -> std::io::Result<()>,
) -> Result<bool, (bool, std::io::Error)> {
    let wanted = !current;
    save(wanted).map(|()| wanted).map_err(|err| (current, err))
}
