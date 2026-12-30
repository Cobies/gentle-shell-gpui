//! Named workspaces: create, switch, rename, delete, branch switching.

use super::*;
use crate::shared::language;

/// Normalizes the saved session list and every workspace's session, and
/// resolves which session and workspace the window shows on restore: the
/// saved `current` when that workspace belongs to the current session, else
/// the most recently active workspace of that session, else the
/// `workspaces.len()` sentinel when the session has no workspaces.
pub(super) fn restore_sessions(saved: &mut SavedState) -> (Vec<String>, String, usize) {
    use gentle_core::workspace_sessions::{
        DEFAULT_SESSION, find, label_or_default, session_indexes,
    };
    let mut sessions: Vec<String> = Vec::new();
    for raw in &saved.sessions {
        let label = label_or_default(Some(raw.as_str())).to_string();
        if find(&sessions, &label).is_none() {
            sessions.push(label);
        }
    }
    for workspace in &mut saved.workspaces {
        workspace.session = label_or_default(Some(workspace.session.as_str())).to_string();
        if find(&sessions, &workspace.session).is_none() {
            sessions.push(workspace.session.clone());
        }
    }
    if sessions.is_empty() {
        sessions.push(DEFAULT_SESSION.to_string());
    }
    let raw_current = saved.current_session.trim();
    let active = if raw_current.is_empty() {
        None
    } else {
        find(&sessions, raw_current)
    }
    .or_else(|| find(&sessions, DEFAULT_SESSION))
    .unwrap_or(0);
    let current_session = sessions[active].clone();
    let current = if saved.current < saved.workspaces.len()
        && saved.workspaces[saved.current]
            .session
            .eq_ignore_ascii_case(&current_session)
    {
        saved.current
    } else {
        session_indexes(
            saved
                .workspaces
                .iter()
                .map(|workspace| Some(workspace.session.as_str())),
            &current_session,
        )
        .into_iter()
        .max_by_key(|&index| saved.workspaces[index].last_active)
        .unwrap_or(saved.workspaces.len())
    };
    saved.sessions = sessions.clone();
    saved.current_session = current_session.clone();
    saved.hidden_sessions = gentle_core::workspace_sessions::normalize_hidden(
        &saved.hidden_sessions,
        &sessions,
        &current_session,
    );
    (sessions, current_session, current)
}

impl Workspace {
    /// Global indexes of the workspaces in `current_session`, stored order.
    pub(super) fn visible_space_indexes(&self) -> Vec<usize> {
        gentle_core::workspace_sessions::session_indexes(
            self.spaces.iter().map(|space| Some(space.session.as_str())),
            &self.current_session,
        )
    }

    /// Whether `index` is a workspace of the active session.
    pub(super) fn in_active_session(&self, index: usize) -> bool {
        self.spaces
            .get(index)
            .is_some_and(|space| space.in_session(&self.current_session))
    }

    /// Most recently active workspace of the active session, if any.
    fn most_recent_visible(&self) -> Option<usize> {
        self.visible_space_indexes()
            .into_iter()
            .max_by_key(|&index| self.spaces[index].last_active)
    }

    /// The shown workspace; `None` before the first one is created (no saved
    /// workspace and no folder at launch: the explorer asks for one) and
    /// whenever the active session has no workspaces.
    pub(super) fn space(&self) -> Option<&Space> {
        self.in_active_session(self.current)
            .then(|| self.spaces.get(self.current))
            .flatten()
    }

    pub(super) fn space_mut(&mut self) -> Option<&mut Space> {
        if !self.in_active_session(self.current) {
            return None;
        }
        self.spaces.get_mut(self.current)
    }

    /// With no workspace open a new tab has no folder: the explorer opens
    /// (unless it already shows) to choose one. Whether there was none.
    pub(super) fn ask_for_workspace(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.visible_space_indexes().is_empty() {
            return false;
        }
        if !matches!(self.overlay, Some((Overlay::Explorer(_), _))) {
            self.open_explorer(window, cx);
        }
        true
    }

    pub(super) fn push_space(&mut self, name: Option<String>, root: PathBuf) -> usize {
        let base = name.unwrap_or_else(|| ui::split_path(&root).1);
        let visible = self.visible_space_indexes();
        let name = workspaces::unique_name(
            visible
                .iter()
                .map(|&index| self.spaces[index].name.as_str()),
            &base,
        );
        let mut space = Space::new(name, root);
        space.session = self.current_session.clone();
        self.spaces.push(space);
        self.spaces.len() - 1
    }

    /// What a launch shows once the saved workspaces are restored: the one
    /// rooted at `folder` (the command-line argument, created when new),
    /// else the one shown last; `prompt` opens in a new agent tab there.
    /// With neither, the Command center shows and no tab is opened, so no
    /// agent starts. With neither a saved workspace nor a folder none is
    /// created: the explorer opens to choose one (a prompt opens in the
    /// launch folder, which becomes the first workspace).
    pub(super) fn show_launch(
        &mut self,
        folder: Option<PathBuf>,
        prompt: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if folder.is_none() && prompt.is_none() {
            self.show_command_center(window, cx);
        }
        let target = match folder {
            Some(folder) => {
                let visible = self.visible_space_indexes();
                match visible.into_iter().find(|&i| self.spaces[i].root == folder) {
                    Some(index) => index,
                    None => self.push_space(None, folder),
                }
            }
            None if self.visible_space_indexes().is_empty() => {
                match prompt {
                    Some(prompt) => {
                        let root = self.root();
                        self.open_tab(PaneKind::Agent, root, Some(prompt), None, window, cx);
                    }
                    None => self.open_explorer(window, cx),
                }
                return;
            }
            None if self.in_active_session(self.current) => self.current,
            None => self.most_recent_visible().unwrap_or(self.spaces.len()),
        };
        self.current = target;
        if let Some(prompt) = prompt {
            let root = self.spaces[target].root.clone();
            self.open_tab(PaneKind::Agent, root, Some(prompt), None, window, cx);
        } else if self.home.is_none() {
            let active = self.spaces[target].active;
            self.activate(active, window, cx);
        }
        self.spaces[target].last_active = workspaces::now();
        self.remember_folder(self.spaces[target].root.clone());
    }

    /// `root` was opened or closed as a workspace: it heads the recent
    /// folders (saved with the workspaces).
    fn remember_folder(&mut self, root: PathBuf) {
        gentle_core::workspaces::remember_folder(
            &mut self.recent_folders,
            workspaces::root_key(root),
        );
    }

    /// The user removed `folder` from the recent folders: it isn't offered
    /// again until it is opened or closed as a workspace. `folder` is the
    /// stored entry and is matched as is: canonicalizing it could pick a
    /// different entry (a symlink to another remembered folder).
    pub(super) fn forget_folder(&mut self, folder: &Path, cx: &mut Context<Self>) {
        gentle_core::workspaces::forget_folder(&mut self.recent_folders, folder);
        self.schedule_save(cx);
        cx.notify();
    }

    /// The recent folders that still exist, most recent first, checked off
    /// the UI thread. One gone from disk stays remembered (an unplugged drive
    /// may come back).
    pub(super) fn recent_folders(&self, cx: &App) -> Task<Vec<PathBuf>> {
        let remembered = self.recent_folders.clone();
        cx.background_executor()
            .spawn(async move { workspaces::existing_folders(remembered) })
    }

    /// [`Self::recent_folders`] without those a workspace is open at: the
    /// palette lists the open workspaces already.
    pub(super) fn recent_folders_without_workspace(&self, cx: &App) -> Task<Vec<PathBuf>> {
        let remembered = self.recent_folders.clone();
        let visible = self.visible_space_indexes();
        let roots = visible
            .iter()
            .map(|&index| self.spaces[index].root.clone())
            .collect();
        cx.background_executor().spawn(async move {
            workspaces::without_workspace(workspaces::existing_folders(remembered), roots)
        })
    }

    /// A click on a workspace's row: switch to it; when it is the shown one
    /// while a machine is selected, make it the selection again. A tab of
    /// this computer comes back when it has one, and the keyboard returns
    /// to the window, so ⌘O, ⌘T and the other shortcuts act here.
    pub(super) fn select_workspace(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.in_active_session(index) {
            return;
        }
        if index != self.current {
            self.switch_workspace(index, window, cx);
            return;
        }
        let space = &self.spaces[index];
        let shown_remote = space
            .tabs
            .get(space.active)
            .is_some_and(|tab| self.tab_machine(&tab.state, cx).is_some());
        let local = space
            .tabs
            .iter()
            .rposition(|tab| self.tab_machine(&tab.state, cx).is_none());
        match local {
            Some(local) if shown_remote => self.activate(local, window, cx),
            _ if self.home.is_some() => self.switch_workspace(index, window, cx),
            _ => self.focus_active(window, cx),
        }
        self.selected_machine = None;
        cx.notify();
    }

    pub(super) fn switch_workspace(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.in_active_session(index) {
            return;
        }
        self.close_popups(window, cx);
        // Selection belongs to the shown workspace; it does not survive a switch.
        self.clear_tab_selection(cx);
        // A rename left by switching keeps its name, like a blur.
        self.finish_workspace_rename(true, window, cx);
        let changed = index != self.current;
        self.current = index;
        self.home = None;
        if !self.spaces[index].tabs.is_empty() {
            let active = self.spaces[index].active;
            self.activate(active, window, cx);
        } else {
            // An empty workspace has no pane to own the keyboard: keep the
            // root handle focused so the window-level shortcuts stay
            // reachable there.
            self.focus_active(window, cx);
            // It is the selection now, not a machine.
            self.selected_machine = None;
        }
        self.record_workspace_visit(index);
        if changed {
            cx.emit(WorkspaceEvent::RootChanged(self.spaces[index].root.clone()));
        }
        self.schedule_save(cx);
        cx.notify();
    }

    fn record_workspace_visit(&mut self, index: usize) {
        self.spaces[index].last_active = workspaces::now();
        self.remember_folder(self.spaces[index].root.clone());
    }

    /// Select for a guarded create. Persist the live snapshot on the UI thread
    /// before changing focus, notifying observers, or touching tabs. The
    /// atomic store leaves the old catalog on disk if the save fails.
    pub(super) fn save_workspace_selection(
        &mut self,
        index: usize,
        appended: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> std::io::Result<()> {
        let previous = self.current;
        let last_active = self.spaces[index].last_active;
        let recent_folders = self.recent_folders.clone();
        self.current = index;
        self.record_workspace_visit(index);
        if let Err(error) = workspaces::save(&self.snapshot(cx)) {
            self.current = previous;
            self.recent_folders = recent_folders;
            if appended {
                self.spaces.pop();
            } else {
                self.spaces[index].last_active = last_active;
            }
            return Err(error);
        }

        self.close_popups(window, cx);
        self.clear_tab_selection(cx);
        self.selected_machine = None;
        self.home = None;
        self.dismiss_floating_terminal(cx);
        // A native tab activation can start a restored agent or terminal.
        // Leave those tabs dormant until the Desktop user opens one.
        if appended
            && self.visible_space_indexes().len() == 1
            && matches!(self.overlay, Some((Overlay::Explorer(_), _)))
        {
            self.close_overlay(window, cx);
        } else if self.overlay.is_none()
            && !window.has_active_dialog(cx)
            && !window.has_active_sheet(cx)
        {
            self.focus_active(window, cx);
        }
        if appended || index != previous {
            cx.emit(WorkspaceEvent::RootChanged(self.spaces[index].root.clone()));
        }
        cx.notify();
        Ok(())
    }

    /// Next / previous workspace in sidebar order, wrapping around; with
    /// zero or one workspace nothing changes.
    pub(super) fn step_workspace(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let order = self.workspace_sidebar_order();
        let Some(at) = order.iter().position(|&index| index == self.current) else {
            return;
        };
        let all = vec![true; order.len()];
        if let Some(step) = gentle_core::workspaces::step(&all, at, forward) {
            self.switch_workspace(order[step], window, cx);
        }
    }

    /// Global workspace indexes of the active session in the order the
    /// sidebar draws them: a project group's members together, at its first
    /// member's place.
    pub(super) fn workspace_sidebar_order(&self) -> Vec<usize> {
        let visible = self.visible_space_indexes();
        gentle_core::workspaces::sidebar_order(
            visible
                .iter()
                .map(|&index| self.spaces[index].project_group.as_deref()),
        )
        .into_iter()
        .map(|local| visible[local])
        .collect()
    }

    /// Workspace `n` (1-based) in sidebar order; 9 is the last one. Nothing
    /// happens when there is no such workspace.
    pub(super) fn go_to_workspace(
        &mut self,
        n: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let order = self.workspace_sidebar_order();
        let at = if n == 9 {
            order.len().saturating_sub(1)
        } else {
            n.saturating_sub(1)
        };
        if let Some(&index) = order.get(at) {
            self.switch_workspace(index, window, cx);
        }
    }

    pub(super) fn create_workspace(
        &mut self,
        name: Option<String>,
        root: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // The first workspace is at the index shown before it existed, so
        // switching to it is no change: the Files sidebar, rooted at the
        // launch folder until now, is told here.
        let first = self.visible_space_indexes().is_empty();
        let index = self.push_space(name.filter(|n| !n.trim().is_empty()), root);
        self.switch_workspace(index, window, cx);
        if first {
            cx.emit(WorkspaceEvent::RootChanged(self.spaces[index].root.clone()));
        }
    }

    /// A new empty workspace at `root`, behind what is shown: its place.
    pub(super) fn add_workspace(
        &mut self,
        name: Option<String>,
        root: PathBuf,
        cx: &mut Context<Self>,
    ) -> usize {
        let index = self.push_space(name, root);
        self.record_workspace_visit(index);
        // The first one is the shown one, as in `create_workspace`.
        if self.spaces.len() == 1 {
            cx.emit(WorkspaceEvent::RootChanged(self.spaces[index].root.clone()));
        }
        self.schedule_save(cx);
        cx.notify();
        index
    }

    /// The place of the workspace rooted at `folder`, created empty when
    /// there's none: [`Self::show_folder`], without showing it.
    pub(super) fn workspace_at(&mut self, folder: PathBuf, cx: &mut Context<Self>) -> usize {
        let folder = workspaces::root_key(folder);
        match workspaces::find_root(self.spaces.iter().map(|s| &s.root), &folder) {
            Some(index) => index,
            None => self.add_workspace(None, folder, cx),
        }
    }

    /// Open a new tab in a specific workspace, using its root rather than
    /// the working directory of a previously focused agent.
    pub(super) fn open_workspace_tab(
        &mut self,
        index: usize,
        kind: PaneKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.in_active_session(index) {
            return;
        }
        let Some(space) = self.spaces.get_mut(index) else {
            return;
        };
        space.sidebar_expanded = true;
        let root = space.root.clone();
        if index != self.current {
            self.switch_workspace(index, window, cx);
        }
        self.open_tab(kind, root, None, None, window, cx);
        self.schedule_save(cx);
        cx.notify();
    }

    /// Point the shown workspace at another folder: the sidebar re-roots on
    /// [`WorkspaceEvent::RootChanged`] and new tabs open there. Open tabs
    /// keep their own folders.
    pub(super) fn set_root(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        let Some(space) = self.space_mut() else {
            return;
        };
        if space.root == root || !root.is_dir() {
            return;
        }
        space.root = root.clone();
        cx.emit(WorkspaceEvent::RootChanged(root));
        self.schedule_save(cx);
        cx.notify();
    }

    /// The Files sidebar's search field: the palette's file finder.
    pub fn search_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_palette(Category::Files, window, cx);
    }

    /// The sidebar header: pick a folder, [`Self::set_root`] to it and move
    /// the focused agent there too, so the files shown are the ones it works
    /// on. An agent with a conversation asks first (it restarts fresh).
    /// With a pane of another machine focused, that machine's explorer
    /// instead, to show another of its folders in the tab
    /// ([`Self::browse_focused_machine`]).
    pub fn choose_root(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(fingerprint) = self.focused_machine(cx) {
            self.browse_focused_machine(fingerprint, window, cx);
            return;
        }
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(language::text(cx, "workspace.open_folder").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = paths.await else {
                return;
            };
            let Some(path) = paths.pop() else { return };
            let _ = this.update_in(cx, |this, window, cx| this.move_root(path, window, cx));
        })
        .detach();
    }

    /// [`Self::choose_root`]'s pick: the sidebar and the focused agent follow
    /// `root`, after a confirmation when the agent would lose a conversation.
    fn move_root(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let focused = self.focused_pane();
        // A canvas's agent floats in it instead of being the pane's.
        let canvas = focused.and_then(|id| self.canvas_view(id).map(|view| (id, view)));
        let agent = focused
            .and_then(|id| self.panes.get(&id))
            .and_then(|pane| pane.session.clone())
            .or_else(|| {
                canvas
                    .as_ref()
                    .and_then(|(_, view)| view.read(cx).agent_session())
            })
            .filter(|session| *session.read(cx).cwd() != root);
        if !agent
            .as_ref()
            .is_some_and(|agent| agent.read(cx).has_conversation())
        {
            self.commit_root(root, agent, canvas, window, cx);
            return;
        }
        let folder = ui::split_path(&root).1;
        let title = format!(
            "{} \u{201c}{folder}\u{201d}?",
            language::text(cx, "workspace.move_agent.title.prefix")
        );
        let description = language::text(cx, "workspace.move_agent.why");
        let this = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, cx| {
            let (this, agent, canvas, root) =
                (this.clone(), agent.clone(), canvas.clone(), root.clone());
            alert
                .title(title.clone())
                .description(description.clone())
                .ok_text(language::text(cx, "workspace.move_agent.ok"))
                .show_cancel(true)
                .on_ok(move |_, window, cx| {
                    let (agent, canvas, root) = (agent.clone(), canvas.clone(), root.clone());
                    let _ = this.update(cx, |this, cx| {
                        this.commit_root(root, agent, canvas, window, cx)
                    });
                    true
                })
        });
    }

    /// Move the sidebar, the focused `canvas` pane (where its agent starts)
    /// and `agent` to `root`.
    fn commit_root(
        &mut self,
        root: PathBuf,
        agent: Option<Entity<SessionView>>,
        canvas: Option<(PaneId, Entity<CanvasView>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((id, view)) = canvas {
            view.update(cx, |view, _| view.set_cwd(root.clone()));
            if let Some(pane) = self.panes.get_mut(&id) {
                pane.cwd = root.clone();
            }
            // Saved even when the sidebar already shows `root`.
            self.schedule_save(cx);
        }
        if let Some(agent) = agent {
            agent.update(cx, |agent, cx| agent.change_cwd(root.clone(), window, cx));
        }
        self.set_root(root, cx);
    }

    pub(super) fn rename_workspace(&mut self, index: usize, name: String, cx: &mut Context<Self>) {
        if !self.in_active_session(index) {
            return;
        }
        self.replace_workspace_name(index, &name);
        self.schedule_save(cx);
        cx.notify();
    }

    pub(super) fn replace_workspace_name(&mut self, index: usize, name: &str) -> Option<String> {
        if !self.in_active_session(index) {
            return None;
        }
        let visible = self.visible_space_indexes();
        let others = visible
            .iter()
            .filter(|&&i| i != index)
            .map(|&i| self.spaces[i].name.as_str());
        let name = workspaces::unique_name(others, name);
        self.spaces
            .get_mut(index)
            .map(|space| std::mem::replace(&mut space.name, name))
    }

    pub(super) fn confirm_delete_workspace(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(space) = self.spaces.get(index) else {
            return;
        };
        if !space.in_session(&self.current_session) {
            return;
        }
        let title = format!(
            "{} \u{201c}{}\u{201d}?",
            language::text(cx, "workspace.delete.title.prefix"),
            space.name
        );
        let tabs = space.tabs.len();
        let description = format!(
            "{} {tabs} {} {}",
            language::text(cx, "workspace.delete.tabs.prefix"),
            language::text(
                cx,
                if tabs == 1 {
                    "workspace.delete.tabs.one"
                } else {
                    "workspace.delete.tabs.other"
                }
            ),
            language::text(cx, "workspace.delete.tabs.suffix")
        );
        let this = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, cx| {
            let this = this.clone();
            alert
                .title(title.clone())
                .description(description.clone())
                .ok_text(language::text(cx, "workspace.menu.delete"))
                .ok_variant(ButtonVariant::Danger)
                .show_cancel(true)
                .on_ok(move |_, window, cx| {
                    let _ = this.update(cx, |this, cx| this.delete_workspace(index, window, cx));
                    true
                })
        });
    }

    pub(super) fn delete_workspace(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.in_active_session(index) {
            return;
        }
        self.close_popups(window, cx);
        self.finish_workspace_rename(false, window, cx);
        let mut emptied = false;
        if index == self.current {
            match self.previous_workspace(index) {
                Some(next) => {
                    if self.home.is_some() {
                        // Removing opens nothing: the Command center stays.
                        self.current = next;
                        cx.emit(WorkspaceEvent::RootChanged(self.spaces[next].root.clone()));
                    } else {
                        self.switch_workspace(next, window, cx);
                    }
                }
                None => emptied = true,
            }
        }
        let space = self.spaces.remove(index);
        self.remember_folder(space.root.clone());
        self.forget_closed_in(index);
        self.retire_space(&space, cx);
        if emptied {
            self.current = self.spaces.len();
            self.selected_machine = None;
            self.focus_active(window, cx);
            cx.emit(WorkspaceEvent::RootChanged(self.root()));
        } else if self.current > index {
            self.current -= 1;
        }
        // Workspace-indexed state follows the shift, or goes with the workspace.
        self.tab_selection = self.tab_selection.take().and_then(|sel| {
            let moved =
                gentle_core::workspaces::adjust_workspace_index_after_delete(sel.space, index);
            super::tab_panel::remap_selection_space(Some(sel), moved)
        });
        self.schedule_save(cx);
        cx.notify();
    }

    /// Close a removed workspace's panes as workspace deletion does: agents a
    /// server runs are left running detached; every other session drops its
    /// PiProcess and shuts its backend down.
    fn retire_space(&mut self, space: &Space, cx: &mut App) {
        for tab in &space.tabs {
            for pane in tab.leaves() {
                if let Some(agent) = self.pane_agent(pane, cx) {
                    agent.update(cx, |agent, _| agent.leave_running());
                }
                self.drop_pane(pane, cx);
            }
        }
    }

    /// The workspace of the active session shown last before `index`: where
    /// deleting `index` switches to. `None` when it is the only one.
    pub(super) fn previous_workspace(&self, index: usize) -> Option<usize> {
        self.visible_space_indexes()
            .into_iter()
            .filter(|i| *i != index)
            .max_by_key(|i| self.spaces[*i].last_active)
    }

    /// Drag a workspace row in the vertical sidebar to reorder workspaces:
    /// put them in `order` (`order[new_index]` is the old index).
    /// The shown workspace is tracked by identity and every
    /// workspace-indexed state is remapped (dropped when it has no new
    /// index). Open menus and the badge picker close, since they hold
    /// workspace indexes.
    pub(super) fn apply_workspace_order(
        &mut self,
        order: &[usize],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // `order` lists the active session's global indexes in their new
        // stored order; other sessions stay in their slots untouched.
        let active = self.visible_space_indexes();
        let mut sorted = order.to_vec();
        sorted.sort_unstable();
        if sorted != active {
            return;
        }
        self.close_popups(window, cx);
        let mut mapping: Vec<usize> = (0..self.spaces.len()).collect();
        for (&slot, &old_index) in active.iter().zip(order) {
            mapping[slot] = old_index;
        }
        let remap = gentle_core::workspaces::workspace_index_remap(&mapping);

        let mut old: Vec<Option<Space>> = self.spaces.drain(..).map(Some).collect();
        self.spaces = mapping
            .iter()
            .filter_map(|old_index| old.get_mut(*old_index).and_then(Option::take))
            .collect();

        self.current = if self.current >= self.spaces.len() {
            self.spaces.len()
        } else {
            remap.get(self.current).copied().unwrap_or(0)
        };
        self.workspace_rename = self.workspace_rename.take().and_then(|mut rename| {
            rename.index = *remap.get(rename.index)?;
            Some(rename)
        });
        self.closed
            .retain_mut(|closed| match remap.get(closed.space) {
                Some(new) => {
                    closed.space = *new;
                    true
                }
                None => false,
            });
        let selection_space = self
            .tab_selection
            .as_ref()
            .and_then(|sel| remap.get(sel.space).copied());
        self.tab_selection =
            super::tab_panel::remap_selection_space(self.tab_selection.take(), selection_space);
        self.schedule_save(cx);
        cx.notify();
    }

    /// The sessions shown in the bar, the menu and `session list`: every
    /// session except the hidden ones.
    pub(super) fn visible_sessions(&self) -> Vec<&String> {
        self.sessions
            .iter()
            .filter(|name| !gentle_core::workspace_sessions::is_hidden(&self.hidden_sessions, name))
            .collect()
    }

    /// Hide session `label` from the bar and its menu, keeping its workspaces,
    /// tabs and agents saved and alive. Hiding the shown session switches to
    /// another visible session; the last visible one cannot be hidden.
    pub(super) fn hide_session(
        &mut self,
        label: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        use gentle_core::workspace_sessions::{find, is_hidden};
        let Some(index) = find(&self.sessions, label) else {
            return Err(
                language::text(cx, "workspace.session.error.not_found").replace("{}", label)
            );
        };
        let name = self.sessions[index].clone();
        if is_hidden(&self.hidden_sessions, &name) {
            return Ok(());
        }
        if name.eq_ignore_ascii_case(&self.current_session) {
            let next = self
                .sessions
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != index)
                .find(|(_, other)| !is_hidden(&self.hidden_sessions, other))
                .map(|(i, _)| i);
            let Some(next) = next else {
                return Err(language::text(cx, "workspace.session.error.last_visible"));
            };
            let next_label = self.sessions[next].clone();
            self.switch_session(&next_label, window, cx)?;
        }
        if !is_hidden(&self.hidden_sessions, &name) {
            self.hidden_sessions.push(name);
        }
        self.schedule_save(cx);
        cx.notify();
        Ok(())
    }

    /// Bring a hidden session back: it leaves the hidden list and becomes
    /// the shown session again.
    pub(super) fn show_session(
        &mut self,
        label: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        use gentle_core::workspace_sessions::find;
        let Some(index) = find(&self.sessions, label) else {
            return Err(
                language::text(cx, "workspace.session.error.not_found").replace("{}", label)
            );
        };
        let name = self.sessions[index].clone();
        self.hidden_sessions
            .retain(|entry| !entry.eq_ignore_ascii_case(&name));
        self.switch_session(&name, window, cx)?;
        self.schedule_save(cx);
        cx.notify();
        Ok(())
    }

    /// Switch the visible workspace set to the session named `label`.
    /// Unknown names and the already-active session are errors/no-ops; on a
    /// change the other session's panes and agents stay alive untouched, and
    /// this session's most recently active workspace (or the empty sentinel)
    /// becomes current.
    pub(super) fn switch_session(
        &mut self,
        label: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        use gentle_core::workspace_sessions::find;
        let Some(index) = find(&self.sessions, label) else {
            return Err(
                language::text(cx, "workspace.session.error.not_found").replace("{}", label)
            );
        };
        let target_session = self.sessions[index].clone();
        if target_session.eq_ignore_ascii_case(&self.current_session) {
            return Ok(());
        }
        self.close_popups(window, cx);
        // Selection belongs to the shown workspace; it does not survive a switch.
        self.clear_tab_selection(cx);
        // A rename left by switching keeps its name, like a blur.
        self.finish_workspace_rename(true, window, cx);
        self.current_session = target_session;
        self.current = self.most_recent_visible().unwrap_or(self.spaces.len());
        if let Some(index) = self.in_active_session(self.current).then_some(self.current) {
            if !self.spaces[index].tabs.is_empty() {
                let active = self.spaces[index].active;
                self.activate(active, window, cx);
            } else {
                self.focus_active(window, cx);
                self.selected_machine = None;
            }
            self.spaces[index].last_active = workspaces::now();
            self.remember_folder(self.spaces[index].root.clone());
        } else {
            self.focus_active(window, cx);
            self.selected_machine = None;
        }
        cx.emit(WorkspaceEvent::RootChanged(self.root()));
        self.schedule_save(cx);
        cx.notify();
        Ok(())
    }

    /// Create and switch to a new, empty session.
    pub(super) fn create_session(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        use gentle_core::workspace_sessions::{find, valid_name};
        if !valid_name(name) {
            return Err(language::text(cx, "workspace.session.error.invalid_name"));
        }
        if find(&self.sessions, name).is_some() {
            return Err(language::text(cx, "workspace.session.error.exists").replace("{}", name));
        }
        self.sessions.push(name.to_string());
        self.switch_session(name, window, cx)?;
        self.schedule_save(cx);
        Ok(())
    }

    /// Rename session `old` to `new`, updating every workspace that belongs
    /// to it and the active session name when it was shown.
    pub(super) fn rename_session(
        &mut self,
        old: &str,
        new: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        use gentle_core::workspace_sessions::{find, valid_name};
        let Some(index) = find(&self.sessions, old) else {
            return Err(language::text(cx, "workspace.session.error.not_found").replace("{}", old));
        };
        if !valid_name(new) {
            return Err(language::text(cx, "workspace.session.error.invalid_name"));
        }
        if let Some(existing) = find(&self.sessions, new)
            && existing != index
        {
            return Err(language::text(cx, "workspace.session.error.exists").replace("{}", new));
        }
        let previous = self.sessions[index].clone();
        self.sessions[index] = new.to_string();
        for space in &mut self.spaces {
            if space.in_session(&previous) {
                space.session = new.to_string();
            }
        }
        if self.current_session.eq_ignore_ascii_case(&previous) {
            self.current_session = new.to_string();
        }
        for hidden in &mut self.hidden_sessions {
            if hidden.eq_ignore_ascii_case(&previous) {
                *hidden = new.to_string();
            }
        }
        self.schedule_save(cx);
        cx.notify();
        Ok(())
    }

    /// Delete session `name`: its workspaces close exactly like workspace
    /// deletion, leaving the last session refused. When it was the shown
    /// session, another session takes over with its most recently active
    /// workspace (or the sentinel when it has none).
    pub(super) fn delete_session(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        use gentle_core::workspace_sessions::find;
        let Some(index) = find(&self.sessions, name) else {
            return Err(language::text(cx, "workspace.session.error.not_found").replace("{}", name));
        };
        if self.sessions.len() <= 1 {
            return Err(language::text(cx, "workspace.session.error.last"));
        }
        let label = self.sessions[index].clone();
        let was_active = self.current_session.eq_ignore_ascii_case(&label);
        self.close_popups(window, cx);
        self.finish_workspace_rename(false, window, cx);
        if was_active {
            let next = if index + 1 < self.sessions.len() {
                index + 1
            } else {
                index - 1
            };
            let next_label = self.sessions[next].clone();
            self.switch_session(&next_label, window, cx)?;
        }
        self.sessions.remove(index);
        self.hidden_sessions
            .retain(|entry| !entry.eq_ignore_ascii_case(&label));
        let current_was_sentinel = self.current >= self.spaces.len();
        let removed: Vec<usize> = self
            .spaces
            .iter()
            .enumerate()
            .filter(|(_, space)| space.in_session(&label))
            .map(|(index, _)| index)
            .collect();
        let mut old_to_new: Vec<Option<usize>> = vec![None; self.spaces.len()];
        let mut kept = Vec::with_capacity(self.spaces.len() - removed.len());
        let mut old: Vec<Option<Space>> = self.spaces.drain(..).map(Some).collect();
        for (old_index, slot) in old.iter_mut().enumerate() {
            let Some(space) = slot.take() else {
                continue;
            };
            if removed.binary_search(&old_index).is_ok() {
                self.remember_folder(space.root.clone());
                self.retire_space(&space, cx);
            } else {
                old_to_new[old_index] = Some(kept.len());
                kept.push(space);
            }
        }
        self.spaces = kept;
        self.current = if current_was_sentinel {
            self.spaces.len()
        } else {
            old_to_new
                .get(self.current)
                .copied()
                .flatten()
                .unwrap_or_else(|| {
                    self.visible_space_indexes()
                        .into_iter()
                        .max_by_key(|&index| self.spaces[index].last_active)
                        .unwrap_or(self.spaces.len())
                })
        };
        self.closed.retain_mut(
            |closed| match old_to_new.get(closed.space).copied().flatten() {
                Some(new) => {
                    closed.space = new;
                    true
                }
                None => false,
            },
        );
        let selection_space = self
            .tab_selection
            .as_ref()
            .and_then(|sel| old_to_new.get(sel.space).copied().flatten());
        self.tab_selection =
            super::tab_panel::remap_selection_space(self.tab_selection.take(), selection_space);
        self.schedule_save(cx);
        cx.notify();
        Ok(())
    }

    pub(super) fn confirm_switch_branch(
        &mut self,
        branch: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.root();
        let title = format!(
            "{} \u{201c}{branch}\u{201d}?",
            language::text(cx, "workspace.branch_switch.title.prefix")
        );
        let description = format!(
            "{} {branch} {} {}. {}",
            language::text(cx, "workspace.branch_switch.why.prefix"),
            language::text(cx, "workspace.branch_switch.why.in"),
            ui::split_path(&root).1,
            language::text(cx, "workspace.branch_switch.why.suffix")
        );
        let this = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, cx| {
            let (this, root, branch) = (this.clone(), root.clone(), branch.clone());
            alert
                .title(title.clone())
                .description(description.clone())
                .ok_text(language::text(cx, "workspace.branch_switch.ok"))
                .show_cancel(true)
                .on_ok(move |_, window, cx| {
                    let (root, branch) = (root.clone(), branch.clone());
                    let _ = this.update(cx, |_, cx| {
                        cx.spawn_in(window, async move |_, cx| {
                            let label = branch.clone();
                            let result = cx
                                .background_executor()
                                .spawn(async move {
                                    crate::features::palette::switch_branch(&root, &branch)
                                })
                                .await;
                            let _ = cx.update(|window, cx| {
                                let note = match result {
                                    Ok(()) => Notification::success(format!(
                                        "{} {label}",
                                        language::text(cx, "workspace.branch_switched.prefix")
                                    )),
                                    Err(message) => Notification::error(message),
                                };
                                window.push_notification(note, cx);
                            });
                        })
                        .detach();
                    });
                    true
                })
        });
    }

    // ── Panes ───────────────────────────────────────────────────────────────
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;

    use gpui_kit::{Entity, TestAppContext, WindowHandle};

    use super::super::render::tests::drawn_workspaces;
    use super::super::tab_panel::tests::with_workspace;
    use super::{
        ExplorerEvent, NewTab, NewTerminalTab, NextAgent, NextWorkspace, OpenWorkspaces, Overlay,
        PaneKind, PaneTree, PrevAgent, PrevWorkspace, SavedPane, SavedState, SavedTab, Space, Tab,
        TabState, Workspace, WorkspaceEvent, restore_sessions, workspaces,
    };

    /// A folder of its own under the system temp dir, removed when dropped.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "gentle-{name}-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(workspaces::root_key(path))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir(&self.0);
        }
    }

    /// The recent folders the switcher offers, checked right here.
    fn offered(ws: &Workspace) -> Vec<PathBuf> {
        let roots = ws.spaces.iter().map(|space| space.root.clone()).collect();
        workspaces::without_workspace(
            workspaces::existing_folders(ws.recent_folders.clone()),
            roots,
        )
    }

    fn explorer_open(ws: &Workspace) -> bool {
        matches!(ws.overlay, Some((Overlay::Explorer(_), _)))
    }

    /// No saved workspace and no folder: none is created, the explorer
    /// opens on the launch folder, and the empty list is what gets saved,
    /// so the next launch opens the explorer again.
    #[gpui::test]
    fn a_launch_without_workspaces_opens_the_explorer(cx: &mut TestAppContext) {
        with_workspace(cx, Vec::new(), 0, |ws, window, cx| {
            ws.show_launch(None, None, window, cx);
            assert!(ws.spaces.is_empty(), "no workspace is created");
            assert!(explorer_open(ws), "the explorer opens");
            assert_eq!(ws.active_cwd(cx), crate::cli::default_cwd());
            assert_eq!(ws.root(), crate::cli::default_cwd());
            assert!(ws.tab().is_none());
            assert!(ws.panes.is_empty());
            assert!(ws.snapshot(cx).workspaces.is_empty(), "an empty list saves");
        });
    }

    /// Closing the explorer leaves the empty state; a new tab there has no
    /// folder, so the explorer opens again and nothing is created.
    #[gpui::test]
    fn without_a_workspace_a_new_tab_asks_for_a_folder(cx: &mut TestAppContext) {
        with_workspace(cx, Vec::new(), 0, |ws, window, cx| {
            ws.show_launch(None, None, window, cx);
            ws.close_overlay(window, cx);
            assert!(ws.overlay.is_none());
            assert!(ws.spaces.is_empty());
            ws.on_new_tab(&NewTab, window, cx);
            assert!(explorer_open(ws), "⌘T opens the explorer");
            // Again while it shows: it stays open.
            ws.on_new_terminal_tab(&NewTerminalTab, window, cx);
            assert!(explorer_open(ws));
            assert!(ws.spaces.is_empty());
            assert!(ws.panes.is_empty());
        });
    }

    /// Choosing a folder in the explorer creates the first workspace there,
    /// with the tab asked for, and the Files sidebar is told its root.
    #[gpui::test]
    fn choosing_a_folder_creates_the_first_workspace(cx: &mut TestAppContext) {
        let folder = Folder::new("first-workspace");
        type Captured = (Entity<Workspace>, WindowHandle<gpui_kit::base::Root>);
        let captured: Rc<RefCell<Option<Captured>>> = Rc::default();
        let out = captured.clone();
        with_workspace(cx, Vec::new(), 0, move |ws, window, cx| {
            ws.show_launch(None, None, window, cx);
            let handle = window.window_handle().downcast().unwrap();
            *out.borrow_mut() = Some((cx.entity(), handle));
        });
        let (workspace, _) = captured.borrow_mut().take().unwrap();
        let roots: Rc<RefCell<Vec<PathBuf>>> = Rc::default();
        let seen = roots.clone();
        cx.update(|cx| {
            cx.subscribe(&workspace, move |_, event: &WorkspaceEvent, _| {
                if let WorkspaceEvent::RootChanged(root) = event {
                    seen.borrow_mut().push(root.clone());
                }
            })
            .detach();
            let Some((Overlay::Explorer(view), _)) = &workspace.read(cx).overlay else {
                panic!("the explorer must be open");
            };
            let chosen = folder.0.clone();
            view.clone()
                .update(cx, |_, cx| cx.emit(ExplorerEvent::OpenTerminal(chosen)));
        });
        cx.run_until_parked();
        cx.read(|cx| {
            let ws = workspace.read(cx);
            assert_eq!(ws.spaces.len(), 1);
            assert_eq!(ws.spaces[ws.current].root, folder.0);
            assert_eq!(ws.spaces[ws.current].tabs.len(), 1);
            assert!(ws.focused_pane().is_some());
            assert!(ws.overlay.is_none());
            assert_eq!(ws.snapshot(cx).workspaces.len(), 1);
        });
        assert_eq!(roots.borrow().as_slice(), std::slice::from_ref(&folder.0));
    }

    /// Open here (⌘↵) in the explorer opens Gentle Shell in that folder: a
    /// new workspace comes with an agent tab, shown; choosing the same folder
    /// again shows that agent instead of opening a second one.
    #[gpui::test]
    fn open_here_opens_an_agent_in_the_folder(cx: &mut TestAppContext) {
        let folder = Folder::new("open-here");
        // A folder that's gone, so the agent starts no backend.
        let chosen = folder.0.join("gone");
        type Captured = Entity<Workspace>;
        let captured: Rc<RefCell<Option<Captured>>> = Rc::default();
        let out = captured.clone();
        with_workspace(cx, Vec::new(), 0, move |_, _, cx| {
            *out.borrow_mut() = Some(cx.entity());
        });
        let workspace = captured.borrow_mut().take().unwrap();
        for _ in 0..2 {
            cx.update(|cx| {
                let window = cx.windows()[0];
                window
                    .update(cx, |_, window, cx| {
                        workspace.update(cx, |ws, cx| ws.open_explorer(window, cx))
                    })
                    .unwrap();
                let Some((Overlay::Explorer(view), _)) = &workspace.read(cx).overlay else {
                    panic!("the explorer must be open");
                };
                let chosen = chosen.clone();
                view.clone()
                    .update(cx, |_, cx| cx.emit(ExplorerEvent::OpenAgent(chosen)));
            });
            cx.run_until_parked();
            cx.read(|cx| {
                let ws = workspace.read(cx);
                assert_eq!(ws.spaces.len(), 1);
                assert_eq!(ws.spaces[ws.current].tabs.len(), 1, "one agent, never two");
                let pane = ws.focused_pane().expect("the agent is shown");
                assert_eq!(ws.panes[&pane].item.kind, PaneKind::Agent);
                assert!(ws.overlay.is_none());
            });
        }
    }

    /// A tab opened with its own folder while no workspace is open (a file
    /// from the explorer, a resumed session, a setup terminal) makes that
    /// folder the first workspace.
    #[gpui::test]
    fn a_tab_opened_without_a_workspace_creates_one_at_its_folder(cx: &mut TestAppContext) {
        let folder = Folder::new("tab-folder");
        let root = folder.0.clone();
        with_workspace(cx, Vec::new(), 0, move |ws, window, cx| {
            ws.open_tab(PaneKind::Terminal, root.clone(), None, None, window, cx);
            assert_eq!(ws.spaces.len(), 1);
            assert_eq!(ws.current, 0);
            assert_eq!(ws.spaces[ws.current].root, root);
            assert_eq!(ws.spaces[ws.current].tabs.len(), 1);
            assert!(ws.focused_pane().is_some());
        });
    }

    /// With a saved workspace and no folder, the one shown last comes back
    /// and nothing opens over it.
    #[gpui::test]
    fn a_launch_restores_the_workspace_shown_last(cx: &mut TestAppContext) {
        let spaces = vec![
            Space::new("A".into(), std::env::temp_dir()),
            Space::new("B".into(), std::env::temp_dir()),
        ];
        with_workspace(cx, spaces, 1, |ws, window, cx| {
            ws.show_launch(None, None, window, cx);
            assert_eq!(ws.spaces.len(), 2);
            assert_eq!(ws.current, 1);
            assert!(ws.overlay.is_none());
        });
    }

    /// Showing a workspace and deleting one remember their folders, most
    /// recent first, and save them. A folder gone from disk stays remembered
    /// but isn't offered; the palette leaves out folders with a workspace.
    #[gpui::test]
    fn opened_and_closed_workspace_folders_are_remembered(cx: &mut TestAppContext) {
        let a = Folder::new("recent-a");
        let b = Folder::new("recent-b");
        let c = Folder::new("recent-c");
        let (a, b, c) = (a.0.clone(), b.0.clone(), c.0.clone());
        let spaces = vec![
            Space::new("A".into(), a.clone()),
            Space::new("B".into(), b.clone()),
            Space::new("C".into(), c.clone()),
        ];
        with_workspace(cx, spaces, 0, move |ws, window, cx| {
            assert!(ws.snapshot(cx).recent_folders.is_empty());
            ws.switch_workspace(1, window, cx);
            ws.switch_workspace(2, window, cx);
            // Shown again: still once, first.
            ws.switch_workspace(1, window, cx);
            ws.switch_workspace(2, window, cx);
            ws.delete_workspace(0, window, cx);
            let remembered = vec![a.clone(), c.clone(), b.clone()];
            assert_eq!(ws.snapshot(cx).recent_folders, remembered);
            assert_eq!(offered(ws), std::slice::from_ref(&a));

            std::fs::remove_dir(&b).unwrap();
            assert_eq!(
                workspaces::existing_folders(ws.recent_folders.clone()),
                [a.clone(), c.clone()]
            );
            assert_eq!(ws.snapshot(cx).recent_folders, remembered);
        });
    }

    /// Issue #1816: a sleeping disk, a stopped WSL distro or a network share
    /// takes seconds to answer, so opening the switcher asks the disk nothing
    /// about the recent folders or the workspaces' roots. What changes right
    /// after it opens is therefore what it shows.
    #[gpui::test]
    fn the_switcher_opens_before_the_recent_folders_are_checked(cx: &mut TestAppContext) {
        let (kept, gone, open) = (
            Folder::new("late-kept"),
            Folder::new("late-gone"),
            Folder::new("late-open"),
        );
        // `open` reached another way, once `inner` exists.
        let inner = open.0.join("inner");
        let spaces = vec![Space::new("A".into(), inner.join(".."))];
        let (ws, mut cx) = drawn_workspaces(cx, spaces, 0, 1200., 1.);
        cx.update(|window, cx| {
            ws.update(cx, |ws, cx| {
                ws.recent_folders = vec![gone.0.clone(), kept.0.clone(), open.0.clone()];
                ws.on_open_workspaces(&OpenWorkspaces, window, cx);
            });
            std::fs::remove_dir(&gone.0).unwrap();
            std::fs::create_dir(&inner).unwrap();
        });
        cx.run_until_parked();
        let listed = ws.read_with(&cx, |ws, cx| {
            let Some((Overlay::Palette(view), _)) = &ws.overlay else {
                panic!("the switcher opens");
            };
            view.read(cx).listed_folders()
        });
        std::fs::remove_dir(&inner).unwrap();
        assert_eq!(listed, std::slice::from_ref(&kept.0));
    }

    /// The same for the folder explorer, which lists them on top.
    #[gpui::test]
    fn the_explorer_opens_before_the_recent_folders_are_checked(cx: &mut TestAppContext) {
        let (root, kept, gone) = (
            Folder::new("late-root"),
            Folder::new("late-shown"),
            Folder::new("late-missing"),
        );
        let spaces = vec![Space::new("A".into(), root.0.clone())];
        let (ws, mut cx) = drawn_workspaces(cx, spaces, 0, 1200., 1.);
        cx.update(|window, cx| {
            ws.update(cx, |ws, cx| {
                ws.recent_folders = vec![gone.0.clone(), kept.0.clone()];
                ws.open_explorer(window, cx);
            });
            std::fs::remove_dir(&gone.0).unwrap();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("explorer-recent-0").is_some());
        assert!(cx.debug_bounds("explorer-recent-1").is_none());
    }

    /// Issue #1075: a recent folder the user removes is gone from the list
    /// and from what is saved, until it is opened as a workspace again.
    #[gpui::test]
    fn a_removed_recent_folder_is_forgotten(cx: &mut TestAppContext) {
        let (fa, fb) = (Folder::new("forget-a"), Folder::new("forget-b"));
        let (a, b) = (fa.0.clone(), fb.0.clone());
        let spaces = vec![
            Space::new("A".into(), a.clone()),
            Space::new("B".into(), b.clone()),
        ];
        with_workspace(cx, spaces, 0, move |ws, window, cx| {
            ws.switch_workspace(1, window, cx);
            ws.delete_workspace(0, window, cx);
            assert_eq!(offered(ws), std::slice::from_ref(&a));
            ws.forget_folder(&a, cx);
            assert!(offered(ws).is_empty());
            assert!(!ws.snapshot(cx).recent_folders.contains(&a));
        });
    }

    /// Removing a recent folder removes exactly the stored entry: one saved
    /// as a symlink to another remembered folder goes, and the folder it
    /// points to stays.
    #[cfg(unix)]
    #[gpui::test]
    fn a_removed_recent_folder_is_matched_as_stored(cx: &mut TestAppContext) {
        let ft = Folder::new("forget-target");
        let target = ft.0.clone();
        let link = std::env::temp_dir().join(format!(
            "gentle-forget-link-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert_ne!(workspaces::root_key(link.clone()), link);
        let spaces = vec![Space::new("A".into(), target.clone())];
        let (stored_link, kept) = (link.clone(), target.clone());
        with_workspace(cx, spaces, 0, move |ws, _window, cx| {
            ws.recent_folders = vec![stored_link.clone(), kept.clone()];
            ws.forget_folder(&stored_link, cx);
            assert_eq!(ws.snapshot(cx).recent_folders, std::slice::from_ref(&kept));
        });
        std::fs::remove_file(&link).unwrap();
    }

    /// A launch remembers the folder it shows.
    #[gpui::test]
    fn a_launch_remembers_the_folder_it_shows(cx: &mut TestAppContext) {
        let folder = Folder::new("launch-recent");
        let root = folder.0.clone();
        let spaces = vec![Space::new("A".into(), root.clone())];
        with_workspace(cx, spaces, 0, move |ws, window, cx| {
            ws.show_launch(None, None, window, cx);
            assert_eq!(ws.snapshot(cx).recent_folders, std::slice::from_ref(&root));
        });
    }

    /// A folder argument still selects its workspace, creating it when new.
    #[gpui::test]
    fn a_launch_with_a_folder_shows_its_workspace(cx: &mut TestAppContext) {
        let folder = Folder::new("launch-folder");
        let root = folder.0.clone();
        let spaces = vec![Space::new("A".into(), std::env::temp_dir())];
        with_workspace(cx, spaces, 0, move |ws, window, cx| {
            ws.show_launch(Some(root.clone()), None, window, cx);
            assert_eq!(ws.spaces.len(), 2);
            assert_eq!(ws.current, 1);
            assert_eq!(ws.spaces[ws.current].root, root);
            assert!(ws.overlay.is_none());
        });
        drop(folder);
        // The same with none saved.
        let folder = Folder::new("launch-folder-alone");
        let root = folder.0.clone();
        with_workspace(cx, Vec::new(), 0, move |ws, window, cx| {
            ws.show_launch(Some(root.clone()), None, window, cx);
            assert_eq!(ws.spaces.len(), 1);
            assert_eq!(ws.spaces[ws.current].root, root);
            assert!(ws.overlay.is_none());
        });
    }

    #[gpui::test]
    fn grouping_a_folder_targets_its_new_or_existing_workspace(cx: &mut TestAppContext) {
        let folder = Folder::new("group-folder");
        let root = folder.0.clone();
        with_workspace(cx, spaces(&["A"]), 0, move |ws, window, cx| {
            for group in ["P", "Q"] {
                ws.show_folder(root.clone(), window, cx);
                ws.assign_workspace_to_group(ws.current, group, cx);
                assert_eq!(ws.spaces.len(), 2);
                assert_eq!(ws.spaces[0].project_group, None);
                assert_eq!(ws.spaces[ws.current].root, root);
                assert_eq!(ws.spaces[ws.current].project_group.as_deref(), Some(group));
                ws.switch_workspace(0, window, cx);
            }
        });
    }

    fn spaces(names: &[&str]) -> Vec<Space> {
        names
            .iter()
            .map(|name| Space::new(name.to_string(), std::env::temp_dir()))
            .collect()
    }

    /// Next / previous workspace follow the sidebar's order and wrap at
    /// both ends; workspace N goes to the Nth (9: the last), and a number
    /// past the last one changes nothing.
    #[gpui::test]
    fn moving_between_workspaces_wraps_in_sidebar_order(cx: &mut TestAppContext) {
        with_workspace(cx, spaces(&["A", "B", "C"]), 0, |ws, window, cx| {
            let mut seen = Vec::new();
            for _ in 0..3 {
                ws.on_next_workspace(&NextWorkspace, window, cx);
                seen.push(ws.current);
            }
            assert_eq!(seen, [1, 2, 0]);
            seen.clear();
            for _ in 0..3 {
                ws.on_prev_workspace(&PrevWorkspace, window, cx);
                seen.push(ws.current);
            }
            assert_eq!(seen, [2, 1, 0]);
            ws.go_to_workspace(2, window, cx);
            assert_eq!(ws.current, 1);
            ws.go_to_workspace(9, window, cx);
            assert_eq!(ws.current, 2);
            ws.go_to_workspace(5, window, cx);
            assert_eq!(ws.current, 2, "there is no fifth workspace");
            assert_eq!(ws.spaces.len(), 3);
            assert!(ws.overlay.is_none());
        });
    }

    /// With one workspace, or none, moving between workspaces does nothing:
    /// no switch, no explorer, nothing created.
    #[gpui::test]
    fn moving_between_workspaces_needs_two(cx: &mut TestAppContext) {
        with_workspace(cx, spaces(&["A"]), 0, |ws, window, cx| {
            ws.on_next_workspace(&NextWorkspace, window, cx);
            ws.on_prev_workspace(&PrevWorkspace, window, cx);
            ws.go_to_workspace(9, window, cx);
            assert_eq!((ws.current, ws.spaces.len()), (0, 1));
            assert!(ws.overlay.is_none());
        });
        with_workspace(cx, Vec::new(), 0, |ws, window, cx| {
            ws.on_next_workspace(&NextWorkspace, window, cx);
            ws.on_prev_workspace(&PrevWorkspace, window, cx);
            ws.on_next_agent(&NextAgent, window, cx);
            ws.on_prev_agent(&PrevAgent, window, cx);
            for n in 1..=9 {
                ws.go_to_workspace(n, window, cx);
            }
            assert!(ws.spaces.is_empty());
            assert!(ws.overlay.is_none(), "no explorer opens");
            assert!(ws.panes.is_empty());
        });
    }

    /// The agent tabs of the shown workspace are the ones whose focused pane
    /// is an agent, as the sidebar marks them, built or not: terminals,
    /// files, canvases and a split whose focused pane is a terminal are not.
    /// With no agent besides the shown tab, next / previous agent stay.
    #[gpui::test]
    fn agent_tabs_are_the_ones_showing_an_agent(cx: &mut TestAppContext) {
        let pane = |kind| SavedPane {
            kind,
            cwd: std::env::temp_dir(),
            path: None,
            session: None,
            title: None,
            served: None,
        };
        let tab = |id, layout: PaneTree<SavedPane>, focused| Tab {
            id,
            pinned: false,
            state: TabState::Unbuilt(SavedTab {
                stamps: Default::default(),
                layout,
                pinned: false,
                focused,
            }),
        };
        let split = || PaneTree::Split {
            axis: crate::shared::pane::SplitAxis::Horizontal,
            ratio: 0.5,
            first: Box::new(PaneTree::Leaf(pane(PaneKind::Agent))),
            second: Box::new(PaneTree::Leaf(pane(PaneKind::Terminal))),
        };
        let mut space = Space::new("A".into(), std::env::temp_dir());
        space.tabs = vec![
            tab(1, PaneTree::Leaf(pane(PaneKind::Agent)), 0),
            tab(2, PaneTree::Leaf(pane(PaneKind::Terminal)), 0),
            tab(3, PaneTree::Leaf(pane(PaneKind::Canvas)), 0),
            tab(4, PaneTree::Leaf(pane(PaneKind::File)), 0),
            tab(5, split(), 1),
            tab(6, split(), 0),
        ];
        let mut other = Space::new("B".into(), std::env::temp_dir());
        other.tabs = vec![tab(7, PaneTree::Leaf(pane(PaneKind::Agent)), 0)];
        with_workspace(cx, vec![space, other], 0, |ws, window, cx| {
            assert_eq!(ws.agent_tabs(), [true, false, false, false, false, true]);
            // A built terminal tab is not one either.
            ws.open_tab(
                PaneKind::Terminal,
                std::env::temp_dir(),
                None,
                None,
                window,
                cx,
            );
            assert_eq!(
                ws.agent_tabs(),
                [true, false, false, false, false, true, false]
            );
            // Only the shown workspace counts: B's agent is not reached.
            ws.spaces[0].tabs.retain(|t| t.id != 1 && t.id != 6);
            ws.spaces[0].active = ws.spaces[0].tabs.len() - 1;
            assert_eq!(ws.agent_tabs(), [false; 5]);
            ws.on_next_agent(&NextAgent, window, cx);
            ws.on_prev_agent(&PrevAgent, window, cx);
            assert_eq!((ws.current, ws.spaces[0].active), (0, 4));
        });
    }

    fn session_space(name: &str, session: &str, root: PathBuf) -> Space {
        let mut space = Space::new(name.to_string(), root);
        space.session = session.to_string();
        space
    }

    /// Workspace sets, sidebar rows, navigation and the palette see only the
    /// active session's workspaces, but every index stays a global index into
    /// `spaces`.
    #[gpui::test]
    fn workspace_sets_are_scoped_to_the_active_session_with_global_indexes(
        cx: &mut TestAppContext,
    ) {
        let temp = std::env::temp_dir();
        let mut a = session_space("A", "default", temp.clone());
        a.last_active = 1;
        a.project_group = Some("P".into());
        let mut b = session_space("B", "work", temp.clone());
        b.last_active = 5;
        b.project_group = Some("G".into());
        let mut c = session_space("C", "default", temp.clone());
        c.last_active = 3;
        let mut d = session_space("D", "work", temp);
        d.last_active = 2;
        d.project_group = Some("G".into());
        with_workspace(cx, vec![a, b, c, d], 1, |ws, window, cx| {
            assert_eq!(ws.current_session, "work");
            assert_eq!(ws.visible_space_indexes(), vec![1, 3]);
            let sidebar = ws.sidebar_spaces(cx);
            assert_eq!(
                sidebar.iter().map(|space| space.index).collect::<Vec<_>>(),
                vec![1, 3]
            );
            assert_eq!(
                sidebar
                    .iter()
                    .map(|space| space.name.to_string())
                    .collect::<Vec<_>>(),
                vec!["B", "D"]
            );
            assert_eq!(ws.workspace_sidebar_order(), vec![1, 3]);
            assert_eq!(
                ws.workspace_rows(cx)
                    .iter()
                    .map(|row| row.index)
                    .collect::<Vec<_>>(),
                vec![1, 3]
            );
            // Switching to another session's global index is ignored.
            ws.switch_workspace(0, window, cx);
            assert_eq!(ws.current, 1);
            ws.select_workspace(2, window, cx);
            assert_eq!(ws.current, 1);
            // Next/previous and GoTo N wrap within the active session only.
            ws.step_workspace(true, window, cx);
            assert_eq!(ws.current, 3);
            ws.step_workspace(true, window, cx);
            assert_eq!(ws.current, 1);
            ws.step_workspace(false, window, cx);
            assert_eq!(ws.current, 3);
            ws.go_to_workspace(2, window, cx);
            assert_eq!(ws.current, 3);
            ws.go_to_workspace(1, window, cx);
            assert_eq!(ws.current, 1);
            ws.go_to_workspace(3, window, cx);
            assert_eq!(ws.current, 1, "there is no third workspace in this session");
        });
    }

    /// Switching sessions changes the visible set and current workspace while
    /// leaving the other session's built tabs and panes in the map, and can
    /// switch back to the workspace it showed last.
    #[gpui::test]
    fn switching_sessions_keeps_other_sessions_panes_alive(cx: &mut TestAppContext) {
        let temp = std::env::temp_dir();
        let mut a = session_space("A", "default", temp.clone());
        a.last_active = 10;
        let mut b = session_space("B", "default", temp.clone());
        b.last_active = 20;
        let mut c = session_space("C", "work", temp.clone());
        c.last_active = 5;
        let mut d = session_space("D", "work", temp);
        d.last_active = 30;
        with_workspace(cx, vec![a, b, c, d], 1, |ws, window, cx| {
            ws.open_workspace_tab(1, PaneKind::Terminal, window, cx);
            let default_pane = ws.focused_pane().unwrap();
            assert_eq!(ws.spaces[1].tabs.len(), 1);

            ws.switch_session("work", window, cx).unwrap();
            assert_eq!(ws.current_session, "work");
            assert_eq!(ws.current, 3, "the most recently active work workspace");
            assert_eq!(ws.visible_space_indexes(), vec![2, 3]);
            assert_eq!(ws.spaces[1].tabs.len(), 1, "default's tab stays");
            assert!(
                ws.panes.contains_key(&default_pane),
                "default pane stays alive"
            );

            ws.open_workspace_tab(3, PaneKind::Terminal, window, cx);
            let work_pane = ws.focused_pane().unwrap();
            assert_eq!(ws.spaces[3].tabs.len(), 1);

            ws.switch_session("default", window, cx).unwrap();
            assert_eq!(ws.current_session, "default");
            assert_eq!(ws.current, 1, "B was default's most recent workspace");
            assert_eq!(ws.focused_pane(), Some(default_pane));
            assert!(ws.panes.contains_key(&work_pane), "work pane stays alive");
            assert_eq!(ws.spaces[3].tabs.len(), 1);

            assert!(ws.switch_session("missing", window, cx).is_err());
            assert_eq!(ws.current_session, "default");
            assert!(ws.switch_session("DEFAULT", window, cx).is_ok());
            assert_eq!(ws.current, 1, "already active is a no-op");
        });
    }

    /// Creating and renaming sessions validates names case-insensitively,
    /// updates every member workspace, and a new session starts empty.
    #[gpui::test]
    fn creating_and_renaming_sessions_validates_and_updates_members(cx: &mut TestAppContext) {
        let folder = Folder::new("session-created");
        let root = folder.0.clone();
        with_workspace(
            cx,
            vec![session_space("A", "default", std::env::temp_dir())],
            0,
            move |ws, window, cx| {
                assert!(ws.create_session("  ", window, cx).is_err());
                assert!(ws.create_session("DEFAULT", window, cx).is_err());
                ws.create_session("work", window, cx).unwrap();
                assert_eq!(ws.sessions, vec!["default", "work"]);
                assert_eq!(ws.current_session, "work");
                assert_eq!(ws.current, ws.spaces.len(), "a new session starts empty");
                assert!(ws.space().is_none());
                assert!(ws.visible_space_indexes().is_empty());

                ws.create_workspace(Some("P".into()), root.clone(), window, cx);
                assert_eq!(ws.current, 1);
                assert_eq!(ws.spaces[1].session, "work");
                assert_eq!(ws.visible_space_indexes(), vec![1]);

                assert!(ws.rename_session("work", "Default", cx).is_err());
                assert!(ws.rename_session("work", " bad ", cx).is_err());
                ws.rename_session("work", "Work", cx).unwrap();
                assert_eq!(ws.sessions, vec!["default", "Work"]);
                assert_eq!(ws.current_session, "Work");
                assert_eq!(ws.spaces[1].session, "Work");
                assert_eq!(ws.spaces[0].session, "default");
                ws.rename_session("Work", "WORK", cx).unwrap();
                assert_eq!(ws.current_session, "WORK");
                assert_eq!(ws.spaces[1].session, "WORK");

                // Workspace names and folders are scoped to each session.
                ws.create_session("other", window, cx).unwrap();
                ws.create_workspace(Some("P".into()), root.clone(), window, cx);
                assert_eq!(
                    ws.spaces.last().unwrap().name,
                    "P",
                    "the same name and folder may exist in another session"
                );
                ws.push_space(Some("P".into()), root);
                assert_eq!(ws.spaces.last().unwrap().name, "P 2");
            },
        );
    }

    /// Deleting a session refuses the last one, closes only its own spaces'
    /// panes, and when active switches to another session's workspace.
    #[gpui::test]
    fn deleting_sessions_closes_only_that_sessions_spaces(cx: &mut TestAppContext) {
        let temp = std::env::temp_dir();
        let mut a = session_space("A", "default", temp.clone());
        a.last_active = 10;
        let mut w1 = session_space("W1", "work", temp.clone());
        w1.last_active = 15;
        let mut b = session_space("B", "default", temp.clone());
        b.last_active = 20;
        let mut w2 = session_space("W2", "work", temp);
        w2.last_active = 25;
        with_workspace(cx, vec![a, w1, b, w2], 1, |ws, window, cx| {
            ws.open_workspace_tab(1, PaneKind::Terminal, window, cx);
            let work1_pane = ws.focused_pane().unwrap();
            ws.open_workspace_tab(3, PaneKind::Terminal, window, cx);
            let work2_pane = ws.focused_pane().unwrap();
            ws.switch_session("default", window, cx).unwrap();
            assert_eq!(ws.current, 2, "B is default's most recent workspace");
            ws.open_workspace_tab(2, PaneKind::Terminal, window, cx);
            let default_pane = ws.focused_pane().unwrap();

            // Delete the inactive session: its spaces and panes go, the
            // default session's current workspace shifts with the removal.
            ws.delete_session("work", window, cx).unwrap();
            assert_eq!(ws.sessions, vec!["default"]);
            assert_eq!(ws.current_session, "default");
            assert_eq!(ws.spaces.len(), 2);
            assert_eq!(ws.current, 1);
            assert_eq!(ws.space().unwrap().name, "B");
            assert!(!ws.panes.contains_key(&work1_pane));
            assert!(!ws.panes.contains_key(&work2_pane));
            assert!(ws.panes.contains_key(&default_pane));
            assert_eq!(ws.spaces[1].tabs.len(), 1);

            // Adding another session and deleting it while active switches
            // back to default's most recently active workspace.
            ws.create_session("work2", window, cx).unwrap();
            ws.create_workspace(None, temp_dir(), window, cx);
            ws.open_workspace_tab(ws.current, PaneKind::Terminal, window, cx);
            let work2_pane = ws.focused_pane().unwrap();
            ws.delete_session("work2", window, cx).unwrap();
            assert_eq!(ws.sessions, vec!["default"]);
            assert_eq!(ws.current_session, "default");
            assert_eq!(ws.space().unwrap().name, "B");
            assert_eq!(ws.current, 1);
            assert!(!ws.panes.contains_key(&work2_pane));
            assert!(ws.panes.contains_key(&default_pane));

            // The last session is refused; unknown names are errors too.
            assert!(ws.delete_session("default", window, cx).is_err());
            assert!(ws.delete_session("missing", window, cx).is_err());
            assert_eq!(ws.sessions, vec!["default"]);
            assert_eq!(ws.spaces.len(), 2);
        });
    }

    /// An empty active session shows no workspace; opening a folder there
    /// creates the workspace inside that session, leaving others untouched.
    #[gpui::test]
    fn an_empty_active_session_opens_workspaces_in_itself(cx: &mut TestAppContext) {
        let folder = Folder::new("empty-session-open");
        let root = folder.0.clone();
        with_workspace(
            cx,
            vec![session_space("A", "default", std::env::temp_dir())],
            0,
            move |ws, window, cx| {
                ws.sessions.push("work".into());
                ws.current_session = "work".into();
                ws.current = ws.spaces.len();
                assert!(ws.space().is_none());
                assert!(ws.visible_space_indexes().is_empty());

                ws.show_folder(root.clone(), window, cx);
                assert_eq!(ws.spaces.len(), 2);
                assert_eq!(ws.spaces[1].session, "work");
                assert_eq!(ws.spaces[1].root, root);
                assert_eq!(ws.current, 1);
                assert_eq!(ws.visible_space_indexes(), vec![1]);
                assert_eq!(ws.spaces[0].session, "default");
                assert_eq!(
                    ws.space().unwrap().name,
                    root.file_name().unwrap().to_string_lossy()
                );
            },
        );
    }

    /// Persistence writes every workspace's session, the session list and the
    /// active session, and restore resolves the current session's workspace
    /// (by `last_active`, or the sentinel when it has none).
    #[gpui::test]
    fn sessions_round_trip_through_the_snapshot(cx: &mut TestAppContext) {
        let temp = std::env::temp_dir();
        let mut a = session_space("A", "default", temp.clone());
        a.last_active = 10;
        let mut b = session_space("B", "default", temp.clone());
        b.last_active = 20;
        let mut c = session_space("C", "work", temp);
        c.last_active = 30;
        with_workspace(cx, vec![a, b, c], 2, |ws, window, cx| {
            ws.sessions.push("empty".into());
            let state = ws.snapshot(cx);
            assert_eq!(state.sessions, vec!["default", "work", "empty"]);
            assert_eq!(state.current_session, "work");
            assert_eq!(state.current, 2);
            assert_eq!(
                state
                    .workspaces
                    .iter()
                    .map(|workspace| workspace.session.as_str())
                    .collect::<Vec<_>>(),
                vec!["default", "default", "work"]
            );
            let json = serde_json::to_string(&state).unwrap();
            let mut loaded: SavedState = serde_json::from_str(&json).unwrap();
            let (sessions, current_session, current) = restore_sessions(&mut loaded);
            assert_eq!(sessions, state.sessions);
            assert_eq!(current_session, "work");
            assert_eq!(current, 2);
            assert_eq!(
                loaded
                    .workspaces
                    .iter()
                    .map(|workspace| workspace.session.as_str())
                    .collect::<Vec<_>>(),
                vec!["default", "default", "work"]
            );

            // A stale current from another session falls back to the active
            // session's most recently active workspace (B, last_active 20).
            let mut stray = state.clone();
            stray.current_session = "default".into();
            stray.current = 2;
            let mut stray: SavedState =
                serde_json::from_str(&serde_json::to_string(&stray).unwrap()).unwrap();
            let (_, current_session, current) = restore_sessions(&mut stray);
            assert_eq!(current_session, "default");
            assert_eq!(current, 1, "B is default's most recently active workspace");

            // Switching back restores that session's own current workspace.
            ws.switch_session("default", window, cx).unwrap();
            assert_eq!(ws.current, 1);
            let state = ws.snapshot(cx);
            assert_eq!(state.current_session, "default");
            assert_eq!(state.current, 1);
            let mut loaded: SavedState =
                serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
            let (_, current_session, current) = restore_sessions(&mut loaded);
            assert_eq!((current_session.as_str(), current), ("default", 1));

            // An empty session writes the sentinel as 0 and restores the
            // sentinel when the active session has no workspaces.
            ws.switch_session("empty", window, cx).unwrap();
            assert_eq!(ws.current, ws.spaces.len());
            assert!(ws.space().is_none());
            let state = ws.snapshot(cx);
            assert_eq!(state.current_session, "empty");
            assert_eq!(state.current, 0, "the sentinel saves as 0");
            let mut loaded: SavedState =
                serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
            let (_, current_session, current) = restore_sessions(&mut loaded);
            assert_eq!(current_session, "empty");
            assert_eq!(
                current,
                loaded.workspaces.len(),
                "an empty session restores the sentinel"
            );
        });
    }

    fn temp_dir() -> PathBuf {
        std::env::temp_dir()
    }
}
