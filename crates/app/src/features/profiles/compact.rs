//! Whether the profile list draws compact one-line rows, saved in the app's
//! `settings.json` as `profilesCompact`; a missing or invalid value keeps the
//! default two-line rows. Without an app data directory the choice is kept
//! for the rest of the run in a process-level holder.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::shared::themes;

/// The key in the app's `settings.json`.
const COMPACT_KEY: &str = "profilesCompact";

/// The density chosen for this run when there is no store path to save it.
static SESSION_COMPACT: AtomicBool = AtomicBool::new(false);

/// The saved choice; the default (two-line rows) when missing or invalid.
pub(super) fn read_compact(path: &Path) -> bool {
    themes::read_key(path, COMPACT_KEY)
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

pub(super) fn write_compact(path: &Path, compact: bool) -> std::io::Result<()> {
    themes::write_key(path, COMPACT_KEY, compact.into())
}

/// The density a new view starts with: the saved value when there is a
/// store path (`saved`), else the choice kept for this run. The run's holder
/// is only read when there is no saved value.
pub(super) fn initial(saved: Option<bool>, session: impl FnOnce() -> bool) -> bool {
    saved.unwrap_or_else(session)
}

/// The density kept for this run when there is no store path.
pub(super) fn session_compact() -> bool {
    SESSION_COMPACT.load(Ordering::Relaxed)
}

/// Keep a toggled density for the rest of the run (no store path).
pub(super) fn remember(compact: bool) {
    SESSION_COMPACT.store(compact, Ordering::Relaxed);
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
