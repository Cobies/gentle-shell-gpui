//! The Sessions panel at the top of the accordion navigator, above
//! Workspaces: active conversations (agent tabs of the active workspace-set)
//! first, then sessions found on disk that no tab shows now, newest first.
//! Disk discovery runs off the UI thread and refreshes on first show, on a
//! workspace-set switch, when the open tabs change, and from the panel's
//! refresh button (never polling).

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use gentle_core::sessions::{
    OpenConversation, SessionSummary, SessionWorkspace, SidebarSession, relative_time,
    sidebar_sessions,
};

use crate::shared::button::ActionButton;

use super::sidebars::saved_title;
use super::*;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// What a refresh last asked for: the active workspace-set and the
/// conversations open in its tabs. Identical keys do not read the disk again.
#[derive(Clone, PartialEq, Eq)]
struct RefreshKey {
    session: String,
    roots: Vec<PathBuf>,
    open: Vec<(Option<PathBuf>, u64)>,
}

/// Discovered sessions for the active workspace-set, with the task that read
/// them and the key it was asked for.
#[derive(Default)]
pub(super) struct State {
    discovered: Vec<SessionSummary>,
    requested: Option<RefreshKey>,
    _task: Option<Task<()>>,
}

/// One agent pane open in a tab now, with where the app reveals it.
struct ActiveTab {
    conversation: OpenConversation,
    conversation_id: u64,
    space: usize,
    tab_id: usize,
    pane: Option<PaneId>,
}

impl Workspace {
    /// The agent conversations open in tabs of the active workspace-set, in
    /// sidebar and tab order. A split's agent panes each count; unbuilt tabs
    /// contribute their saved agent panes.
    fn active_sidebar_tabs(&self, cx: &App) -> Vec<ActiveTab> {
        let mut out = Vec::new();
        for space_index in self.workspace_sidebar_order() {
            let Some(space) = self.spaces.get(space_index) else {
                continue;
            };
            for tab_index in self.tab_display_order(space_index, cx) {
                let Some(tab) = space.tabs.get(tab_index) else {
                    continue;
                };
                match &tab.state {
                    TabState::Built { tree, .. } => {
                        for pane_id in tree.leaves() {
                            let Some(pane) = self.panes.get(&pane_id) else {
                                continue;
                            };
                            if pane.item.kind != PaneKind::Agent {
                                continue;
                            }
                            out.push(ActiveTab {
                                conversation: OpenConversation {
                                    path: pane.session_file.clone(),
                                    title: pane.title.to_string(),
                                    cwd: pane.cwd.clone(),
                                    workspace: space.name.clone(),
                                },
                                conversation_id: pane.conversation,
                                space: space_index,
                                tab_id: tab.id,
                                pane: Some(pane_id),
                            });
                        }
                    }
                    TabState::Unbuilt(saved) => {
                        for saved_pane in saved.layout.leaves() {
                            if saved_pane.kind != PaneKind::Agent {
                                continue;
                            }
                            out.push(ActiveTab {
                                conversation: OpenConversation {
                                    path: saved_pane.session.clone(),
                                    title: saved_title(&saved_pane, cx).to_string(),
                                    cwd: saved_pane.cwd.clone(),
                                    workspace: space.name.clone(),
                                },
                                conversation_id: 0,
                                space: space_index,
                                tab_id: tab.id,
                                pane: None,
                            });
                        }
                    }
                }
            }
        }
        out
    }

    /// The active workspace-set's workspaces, as the panel scopes sessions.
    fn sidebar_session_workspaces(&self) -> Vec<SessionWorkspace> {
        self.visible_space_indexes()
            .into_iter()
            .filter_map(|index| {
                let space = self.spaces.get(index)?;
                Some(SessionWorkspace {
                    root: space.root.clone(),
                    name: space.name.clone(),
                })
            })
            .collect()
    }

    /// Ask for disk discovery when the workspace-set or its open tabs changed
    /// since the last request. Replacing the task cancels the stale read.
    pub(super) fn sync_sidebar_sessions(&mut self, cx: &mut Context<Self>) {
        let active = self.active_sidebar_tabs(cx);
        let key = RefreshKey {
            session: self.current_session.clone(),
            roots: self
                .visible_space_indexes()
                .into_iter()
                .map(|index| self.spaces[index].root.clone())
                .collect(),
            open: active
                .iter()
                .map(|tab| (tab.conversation.path.clone(), tab.conversation_id))
                .collect(),
        };
        if self.sidebar_sessions.requested.as_ref() == Some(&key) {
            return;
        }
        let roots = key.roots.clone();
        self.sidebar_sessions.requested = Some(key);
        let agent = pi_rpc::resolve_homes().agent;
        let task = cx.spawn(async move |this, cx| {
            let discovered =
                cx.background_executor()
                    .spawn(async move {
                        crate::features::sessions::list_sessions_for_roots(&agent, &roots)
                    })
                    .await;
            let _ = this.update(cx, |this, cx| {
                this.sidebar_sessions.discovered = discovered;
                cx.notify();
            });
        });
        self.sidebar_sessions._task = Some(task);
    }

    /// The refresh action: read the disk again even while the key is the same.
    pub(super) fn refresh_sidebar_sessions(&mut self, cx: &mut Context<Self>) {
        self.sidebar_sessions.requested = None;
        self.sync_sidebar_sessions(cx);
        cx.notify();
    }

    /// The Sesiones panel at the top of the accordion sidebar.
    pub(super) fn sessions_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let active = self.active_sidebar_tabs(cx);
        let workspaces = self.sidebar_session_workspaces();
        let open: Vec<OpenConversation> =
            active.iter().map(|tab| tab.conversation.clone()).collect();
        let rows = sidebar_sessions(&workspaces, &open, &self.sidebar_sessions.discovered);
        let now = now_ms();
        let heading = ui::section_label(language::text(cx, "sessions.title"));
        let new_label = language::text(cx, "sessions.sidebar.new");
        let new_tip = language::text(cx, "sessions.new");
        let refresh_tip = language::text(cx, "sessions.sidebar.refresh");
        let all_label = language::text(cx, "sessions.sidebar.all");

        let header = v_flex()
            .px_2()
            .pt_2()
            .pb_1()
            .gap_1()
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .min_w_0()
                    .child(heading)
                    .child(
                        h_flex()
                            .flex_none()
                            .items_center()
                            .gap_0p5()
                            .child(
                                ActionButton::new("sidebar-sessions-new")
                                    .ghost()
                                    .xsmall()
                                    .label(new_label)
                                    .tooltip(new_tip)
                                    .debug_selector(|| "sidebar-sessions-new".into())
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.on_new_tab(&NewTab, window, cx);
                                    })),
                            )
                            .child(
                                ActionButton::new("sidebar-sessions-refresh")
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(IconName::RefreshCw))
                                    .tooltip(refresh_tip)
                                    .debug_selector(|| "sidebar-sessions-refresh".into())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh_sidebar_sessions(cx);
                                    })),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .id("sidebar-sessions-all")
                    .debug_selector(|| "sidebar-sessions-all".into())
                    .h(rems(22. / 16.))
                    .items_center()
                    .gap_1()
                    .rounded_md()
                    .cursor_pointer()
                    .text_xs()
                    .text_color(ui::muted())
                    .hover(|d| d.bg(ui::surface_hover()).text_color(ui::fg()))
                    .when(!self.popups_open(), |d| {
                        let tip = language::text(cx, "sessions.sidebar.all_tip");
                        d.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
                    })
                    .on_click(cx.listener(|this, _, window, cx| this.open_sessions(window, cx)))
                    .child(div().flex_1().min_w_0().truncate().child(all_label))
                    .child(
                        Icon::new(IconName::ChevronRight)
                            .xsmall()
                            .text_color(ui::faint()),
                    ),
            );

        let mut panel = v_flex()
            .id("sidebar-sessions")
            .debug_selector(|| "sidebar-sessions".into())
            .flex_none()
            .gap_px()
            .child(header);
        if rows.is_empty() {
            panel = panel.child(
                v_flex().px_2().child(
                    Self::quiet_row(language::text(cx, "workspace.sidebar.no_sessions"), 0.)
                        .debug_selector(|| "sidebar-sessions-empty".into()),
                ),
            );
            return panel.into_any_element();
        }
        let mut list = v_flex().flex_none().gap_px().px_2();
        for row in rows {
            list = list.child(self.sidebar_session_row(
                &row,
                row.open.and_then(|i| active.get(i)),
                now,
                cx,
            ));
        }
        panel.child(list).into_any_element()
    }

    fn sidebar_session_row(
        &self,
        row: &SidebarSession,
        active: Option<&ActiveTab>,
        now: i64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_active = active.is_some();
        let selected = active.is_some_and(|tab| {
            tab.space == self.current
                && self
                    .spaces
                    .get(self.current)
                    .and_then(|space| space.tabs.get(space.active))
                    .is_some_and(|shown| shown.id == tab.tab_id)
                && tab
                    .pane
                    .is_none_or(|pane| self.focused_pane() == Some(pane))
        });
        let title: SharedString = row.title.clone().into();
        let workspace: SharedString = row.workspace.clone().into();
        let debug = match active {
            Some(tab) => match tab.pane {
                Some(pane) => format!("sidebar-session-active-pane-{pane}"),
                None => format!("sidebar-session-active-tab-{}", tab.tab_id),
            },
            None => format!(
                "sidebar-session-inactive-{}",
                row.path.as_deref().and_then(Path::file_stem).map_or_else(
                    || "session".to_string(),
                    |s| s.to_string_lossy().into_owned()
                )
            ),
        };
        let tip: SharedString = if is_active {
            language::text(cx, "sessions.sidebar.active_tip").into()
        } else {
            language::text(cx, "sessions.sidebar.continue_tip").into()
        };
        let row_id = debug.clone();
        let target_active = active.map(|tab| (tab.space, tab.tab_id, tab.pane));
        let inactive_target = (!is_active && row.path.is_some())
            .then(|| (row.path.clone().unwrap_or_default(), row.cwd.clone()));
        let mut element = h_flex()
            .id(SharedString::from(row_id.clone()))
            .debug_selector(move || debug.clone())
            .relative()
            .flex_none()
            .w_full()
            .min_w_0()
            .min_h(rems(34. / 16.))
            .px_1()
            .pr_2()
            .gap_1p5()
            .rounded_md()
            .cursor_pointer()
            .when(selected, |d| d.bg(ui::raised()))
            .when(!selected, |d| d.hover(|d| d.bg(ui::surface_hover())))
            .when(!self.popups_open(), |d| {
                d.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            });
        element = match (target_active, inactive_target) {
            (Some((space, tab_id, pane)), _) => {
                element.on_click(cx.listener(move |this, _, window, cx| {
                    this.open_active_sidebar_session(space, tab_id, pane, window, cx);
                }))
            }
            (None, Some((path, cwd))) => {
                element.on_click(cx.listener(move |this, _, window, cx| {
                    let path = path.clone();
                    let cwd = cwd.clone();
                    this.open_conversation_in_new_tab(path, cwd, window, cx);
                }))
            }
            (None, None) => element,
        };
        let glyph = if is_active {
            h_flex()
                .flex_none()
                .size(rems(14. / 16.))
                .items_center()
                .justify_center()
                .child(div().size(rems(6. / 16.)).rounded_full().bg(ui::accent()))
                .into_any_element()
        } else {
            h_flex()
                .flex_none()
                .size(rems(14. / 16.))
                .items_center()
                .justify_center()
                .child(Icon::new(IconName::Clock).xsmall().text_color(ui::faint()))
                .into_any_element()
        };
        let mut details = h_flex().min_w_0().gap_1().items_center().child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(rems(ui::SIDEBAR_TEXT_SIZE / 16.))
                .text_color(ui::muted())
                .child(workspace),
        );
        if !is_active {
            details = details.child(
                div()
                    .flex_none()
                    .text_size(rems(ui::SIDEBAR_METADATA_SIZE / 16.))
                    .text_color(ui::faint())
                    .child(relative_time(now, row.modified_ms.unwrap_or(0), &|key| {
                        language::text(cx, key)
                    })),
            );
        }
        element = element.child(glyph).child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_px()
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(rems(ui::SIDEBAR_TEXT_SIZE / 16.))
                        .font_weight(if is_active {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if is_active { ui::fg() } else { ui::muted() })
                        .child(title),
                )
                .child(details),
        );
        if !is_active {
            element = element.child(
                Icon::new(IconName::ArrowRight)
                    .xsmall()
                    .text_color(ui::faint()),
            );
        }
        element.into_any_element()
    }

    /// An active row: show the tab/pane, switching workspace first when needed.
    fn open_active_sidebar_session(
        &mut self,
        space: usize,
        tab_id: usize,
        pane: Option<PaneId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(pane) = pane
            && self.panes.contains_key(&pane)
            && self.pane_location(pane).is_some()
        {
            self.reveal_pane(pane, window, cx);
            return;
        }
        if !self.in_active_session(space) {
            return;
        }
        let Some(tab_index) = self
            .spaces
            .get(space)
            .and_then(|entry| entry.tabs.iter().position(|tab| tab.id == tab_id))
        else {
            return;
        };
        if space != self.current {
            self.spaces[space].active = tab_index;
            self.switch_workspace(space, window, cx);
        } else {
            self.activate(tab_index, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use gpui_kit::{AppContext as _, Modifiers, TestAppContext, VisualTestContext};

    use super::super::render::tests::drawn_workspaces;
    use super::super::view::tests::isolated;
    use super::super::{Invisible, Overlay, Pane, Space, Tab, TabLayout, TabState, Workspace};
    use crate::features::session::InertTestBackend;
    use crate::features::workspaces::{SavedPane, SavedTab};
    use crate::shared::pane::{PaneItem, PaneKind, PaneTree};
    use gentle_core::sessions::session_dir_name;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("gs-sidebar-sessions-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn folder(&self, name: &str) -> PathBuf {
            let path = self.0.join(name);
            std::fs::create_dir_all(&path).unwrap();
            path
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn now_ms() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64
    }

    fn write_session(
        dir: &Path,
        file: &str,
        id: &str,
        cwd: &Path,
        title: &str,
        modified_ms: i64,
    ) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let path = dir.join(file);
        let cwd = serde_json::to_string(&cwd.to_string_lossy()).unwrap();
        let header = format!(
            r#"{{"type":"session","version":3,"id":"{id}","timestamp":"2024-12-03T14:00:00.000Z","cwd":{cwd}}}"#
        );
        let message = format!(
            r#"{{"type":"message","id":"m-{id}","parentId":null,"timestamp":"2024-12-03T14:00:01.000Z","message":{{"role":"user","content":[{{"type":"text","text":"{title}"}}],"timestamp":{modified_ms}}}}}"#
        );
        std::fs::write(&path, format!("{header}\n{message}\n")).unwrap();
        path
    }

    fn sessions_dir(agent: &Path, root: &Path) -> PathBuf {
        agent.join("sessions").join(session_dir_name(root))
    }

    fn saved_agent(cwd: PathBuf, session: Option<PathBuf>, title: &str) -> TabState {
        TabState::Unbuilt(SavedTab {
            layout: PaneTree::Leaf(SavedPane {
                kind: PaneKind::Agent,
                cwd,
                path: None,
                session,
                title: Some(title.to_string()),
                served: None,
            }),
            pinned: false,
            focused: 0,
            stamps: Default::default(),
        })
    }

    fn draw(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| {
            let _ = window.draw(cx);
        });
        cx.run_until_parked();
    }

    fn until(
        cx: &mut VisualTestContext,
        what: &str,
        mut ready: impl FnMut(&mut VisualTestContext) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            draw(cx);
            if ready(cx) {
                return;
            }
            assert!(Instant::now() < deadline, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn click(cx: &mut VisualTestContext, selector: &'static str) {
        let at = cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("missing {selector}"))
            .center();
        cx.simulate_click(at, Modifiers::none());
        draw(cx);
    }

    /// A vertical-tabs workspace with an active unbuilt conversation in A, an
    /// active built one in B, and disk sessions in both folders plus one in
    /// another workspace-set.
    fn panel_workspace(
        cx: &mut TestAppContext,
        scratch: &Scratch,
        agent: &Path,
        now: i64,
    ) -> (
        gpui_kit::Entity<Workspace>,
        VisualTestContext,
        PathBuf,
        PathBuf,
    ) {
        let root_a = scratch.folder("a");
        let root_b = scratch.folder("b");
        let root_c = scratch.folder("c");
        let active_a = write_session(
            &sessions_dir(agent, &root_a),
            "active-a.jsonl",
            "active-a",
            &root_a,
            "Active on disk",
            now - 10 * 3_600_000,
        );
        let active_b = write_session(
            &sessions_dir(agent, &root_b),
            "active-b.jsonl",
            "active-b",
            &root_b,
            "Deep on disk",
            now - 9 * 3_600_000,
        );
        let resume_path = write_session(
            &sessions_dir(agent, &root_a),
            "resume-me.jsonl",
            "resume-1",
            &root_a,
            "Resume me",
            now - 60 * 60_000,
        );
        write_session(
            &sessions_dir(agent, &root_a),
            "older.jsonl",
            "older-1",
            &root_a,
            "Older work",
            now - 2 * 86_400_000,
        );
        write_session(
            &sessions_dir(agent, &root_b),
            "beta.jsonl",
            "beta-1",
            &root_b,
            "Beta work",
            now - 30 * 60_000,
        );
        write_session(
            &sessions_dir(agent, &root_c),
            "hidden.jsonl",
            "hidden-1",
            &root_c,
            "Hidden work",
            now - 5 * 60_000,
        );

        let mut a = Space::new("A".into(), root_a);
        a.tabs.push(Tab {
            id: 1,
            pinned: false,
            state: saved_agent(scratch.folder("a"), Some(active_a), "Current chat"),
        });
        let b = Space::new("B".into(), root_b.clone());
        let mut hidden = Space::new("Hidden".into(), root_c.clone());
        hidden.session = "otra".into();
        hidden.tabs.push(Tab {
            id: 9,
            pinned: false,
            state: saved_agent(root_c, None, "Hidden tab"),
        });
        cx.update(|cx| cx.set_global(InertTestBackend(Default::default())));
        let (workspace, mut cx) = drawn_workspaces(cx, vec![a, b, hidden], 0, 1280., 1.);
        cx.update(|window, cx| {
            workspace.update(cx, |ws, cx| {
                let pane_id = 77;
                ws.panes.insert(
                    pane_id,
                    Pane {
                        item: PaneItem {
                            kind: PaneKind::Agent,
                            view: cx.new(|_| Invisible).into(),
                            focus: cx.focus_handle(),
                            title: Rc::new(|_| "Deep chat".into()),
                            unsaved: None,
                        },
                        session: None,
                        cwd: root_b,
                        path: None,
                        session_file: Some(active_b),
                        conversation: 0,
                        title: "Deep chat".into(),
                        running: false,
                        needs_you: false,
                        todo: None,
                        _subscriptions: Vec::new(),
                    },
                );
                ws.next_id = ws.next_id.max(pane_id + 1);
                ws.spaces[1].tabs.push(Tab {
                    id: 2,
                    pinned: false,
                    state: TabState::Built {
                        zoomed: false,
                        tree: PaneTree::Leaf(pane_id),
                        focused: pane_id,
                    },
                });
                ws.set_tab_layout(TabLayout::Vertical, cx);
                let _ = window;
            });
        });
        (workspace, cx, resume_path, scratch.0.join("a"))
    }

    /// T1/T2/S1-S4: the panel is above Workspaces, lists active rows first in
    /// sidebar order and inactive rows newest first within the workspace-set
    /// folders, dedupes disk copies of active conversations, and the named
    /// workspace-set selector sits at the bottom (still opening its menu); the
    /// compact rail keeps its session button.
    #[gpui::test]
    fn sessions_panel_lists_active_and_inactive_and_relocates_the_workspace_set_selector(
        cx: &mut TestAppContext,
    ) {
        if isolated(
            "features::workspace::sidebar_sessions::tests::sessions_panel_lists_active_and_inactive_and_relocates_the_workspace_set_selector",
        ) {
            return;
        }
        let scratch = Scratch::new("panel");
        let agent = pi_rpc::resolve_homes().agent;
        let now = now_ms();
        let (workspace, mut cx, _resume, _root_a) = panel_workspace(cx, &scratch, &agent, now);

        until(&mut cx, "active and inactive rows", |cx| {
            cx.debug_bounds("sidebar-session-active-tab-1").is_some()
                && cx.debug_bounds("sidebar-session-active-pane-77").is_some()
                && cx
                    .debug_bounds("sidebar-session-inactive-resume-me")
                    .is_some()
                && cx.debug_bounds("sidebar-session-inactive-older").is_some()
                && cx.debug_bounds("sidebar-session-inactive-beta").is_some()
        });
        assert!(
            cx.debug_bounds("sidebar-session-inactive-hidden").is_none(),
            "another workspace-set's session must not list"
        );
        let y = |cx: &mut VisualTestContext, selector: &'static str| {
            cx.debug_bounds(selector)
                .unwrap_or_else(|| panic!("missing {selector}"))
                .top()
        };
        let active_a = y(&mut cx, "sidebar-session-active-tab-1");
        let active_b = y(&mut cx, "sidebar-session-active-pane-77");
        let beta = y(&mut cx, "sidebar-session-inactive-beta");
        let newest = y(&mut cx, "sidebar-session-inactive-resume-me");
        let older = y(&mut cx, "sidebar-session-inactive-older");
        assert!(active_a < active_b, "active rows keep sidebar order");
        assert!(active_b < beta, "active rows come before inactive ones");
        assert!(
            beta < newest && newest < older,
            "inactive rows are newest first"
        );

        let panel = y(&mut cx, "sidebar-sessions");
        let workspaces = y(&mut cx, "sidebar-workspaces");
        let selector = cx
            .debug_bounds("workspace-session-selector")
            .expect("the workspace-set selector")
            .top();
        assert!(panel < workspaces, "Sessions is above Workspaces");
        assert!(
            workspaces < selector,
            "the workspace-set selector moved below the workspace list"
        );

        // Compacting keeps the session menu reachable on the rail.
        cx.update(|_, cx| workspace.update(cx, |ws, cx| ws.set_sidebar_compact(true, cx)));
        draw(&mut cx);
        assert!(cx.debug_bounds("workspace-session-selector").is_none());
        assert!(
            cx.debug_bounds("compact-session").is_some(),
            "the compact rail keeps its session button"
        );
    }

    /// T3/S2: clicking an active row reveals its tab (switching workspace),
    /// an inactive row resumes in a new tab without replacing the current
    /// one, "+ nueva" opens a new agent tab in the shown workspace and
    /// "Ver todas" opens the Sessions overlay.
    #[gpui::test]
    fn sessions_panel_rows_and_actions_work(cx: &mut TestAppContext) {
        if isolated(
            "features::workspace::sidebar_sessions::tests::sessions_panel_rows_and_actions_work",
        ) {
            return;
        }
        let scratch = Scratch::new("actions");
        let agent = pi_rpc::resolve_homes().agent;
        let now = now_ms();
        let (workspace, mut cx, resume_path, root_a) = panel_workspace(cx, &scratch, &agent, now);
        until(&mut cx, "the panel rows", |cx| {
            cx.debug_bounds("sidebar-session-active-pane-77").is_some()
                && cx
                    .debug_bounds("sidebar-session-inactive-resume-me")
                    .is_some()
        });

        // Active row: switch to B and focus its built pane.
        click(&mut cx, "sidebar-session-active-pane-77");
        workspace.read_with(&cx, |ws, _| {
            assert_eq!(ws.current, 1, "switched to the tab's workspace");
            assert_eq!(ws.focused_pane(), Some(77), "revealed the active pane");
        });

        // Inactive row: resume in a new tab, keeping the old tab's pane.
        click(&mut cx, "sidebar-session-inactive-resume-me");
        workspace.read_with(&cx, |ws, _| {
            assert_eq!(ws.spaces[1].tabs.len(), 2, "opened a new tab");
            let kept = ws.spaces[1]
                .tabs
                .iter()
                .find(|tab| tab.id == 2)
                .expect("the current tab stays");
            assert!(kept.state.contains(&77), "its session was not replaced");
            let resumed = ws.focused_pane().expect("the resumed pane");
            assert_ne!(resumed, 77);
            let pane = &ws.panes[&resumed];
            assert_eq!(pane.item.kind, PaneKind::Agent);
            assert_eq!(pane.session_file.as_ref(), Some(&resume_path));
            assert_eq!(pane.cwd, root_a);
        });

        // "+ nueva": a fresh agent tab in the shown workspace.
        let before = workspace.read_with(&cx, |ws, _| ws.spaces[1].tabs.len());
        click(&mut cx, "sidebar-sessions-new");
        workspace.read_with(&cx, |ws, _| {
            assert_eq!(ws.spaces[1].tabs.len(), before + 1);
            let pane = &ws.panes[&ws.focused_pane().expect("the new agent")];
            assert_eq!(pane.item.kind, PaneKind::Agent);
            assert_eq!(pane.session_file, None);
        });

        // "Ver todas": the existing Sessions overlay.
        click(&mut cx, "sidebar-sessions-all");
        workspace.read_with(&cx, |ws, _| {
            assert!(
                matches!(ws.overlay, Some((Overlay::Sessions(_), _))),
                "See all opens the sessions screen"
            );
        });
    }

    /// T1/S4: discovery refreshes from the panel's refresh button and when the
    /// workspace-set changes, scoped to the shown set's folders.
    #[gpui::test]
    fn sessions_panel_refreshes_from_the_button_and_workspace_set_switch(cx: &mut TestAppContext) {
        if isolated(
            "features::workspace::sidebar_sessions::tests::sessions_panel_refreshes_from_the_button_and_workspace_set_switch",
        ) {
            return;
        }
        let scratch = Scratch::new("refresh");
        let agent = pi_rpc::resolve_homes().agent;
        let now = now_ms();
        let root_a = scratch.folder("a");
        let root_d = scratch.folder("d");
        let first = sessions_dir(&agent, &root_a);
        write_session(
            &first,
            "first.jsonl",
            "first-1",
            &root_a,
            "First work",
            now - 2 * 3_600_000,
        );
        let other_set = sessions_dir(&agent, &root_d);
        write_session(
            &other_set,
            "other-set.jsonl",
            "other-1",
            &root_d,
            "Other set work",
            now - 3_600_000,
        );
        let mut a = Space::new("A".into(), root_a.clone());
        a.tabs.push(Tab {
            id: 1,
            pinned: false,
            state: saved_agent(root_a.clone(), None, "Empty agent"),
        });
        let mut d = Space::new("D".into(), root_d);
        d.session = "work".into();
        cx.update(|cx| cx.set_global(InertTestBackend(Default::default())));
        let (workspace, mut cx) = drawn_workspaces(cx, vec![a, d], 0, 1280., 1.);
        cx.update(|window, cx| {
            workspace.update(cx, |ws, cx| {
                ws.set_tab_layout(TabLayout::Vertical, cx);
                let _ = window;
            });
        });
        until(&mut cx, "the first workspace-set's session", |cx| {
            cx.debug_bounds("sidebar-session-inactive-first").is_some()
        });
        assert!(
            cx.debug_bounds("sidebar-session-inactive-other-set")
                .is_none(),
            "another set's folder is out of scope"
        );

        // A session written after the first read appears on refresh.
        write_session(
            &first,
            "second.jsonl",
            "second-1",
            &root_a,
            "Second work",
            now - 30 * 60_000,
        );
        draw(&mut cx);
        assert!(
            cx.debug_bounds("sidebar-session-inactive-second").is_none(),
            "no polling: the new file waits for a refresh"
        );
        click(&mut cx, "sidebar-sessions-refresh");
        until(&mut cx, "the refreshed session", |cx| {
            cx.debug_bounds("sidebar-session-inactive-second").is_some()
        });
        let second = cx
            .debug_bounds("sidebar-session-inactive-second")
            .unwrap()
            .top();
        let first_y = cx
            .debug_bounds("sidebar-session-inactive-first")
            .unwrap()
            .top();
        assert!(second < first_y, "the newer session heads the list");

        // Switching the workspace-set refreshes its folders.
        cx.update(|window, cx| {
            workspace
                .update(cx, |ws, cx| ws.switch_session("work", window, cx))
                .unwrap();
        });
        until(&mut cx, "the other workspace-set's session", |cx| {
            cx.debug_bounds("sidebar-session-inactive-other-set")
                .is_some()
        });
        assert!(
            cx.debug_bounds("sidebar-session-inactive-first").is_none(),
            "the previous set's sessions leave the panel"
        );
        // The relocated workspace-set selector still opens its menu.
        click(&mut cx, "workspace-session-selector");
        workspace.read_with(&cx, |ws, _| {
            assert!(ws.open_menu.is_some(), "the selector menu opens");
        });
    }
}
