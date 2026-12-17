//! The Sessions panel at the top of the accordion navigator, above
//! Workspaces: every named session (the herdr-style workspace sets) as a
//! row, the active one marked with the accent dot, clicking another one
//! switches to it and "+ new" opens the new-session dialog. The full menu
//! (new, rename, delete) stays in the selector at the bottom of the sidebar.

use crate::shared::button::ActionButton;

use super::*;

impl Workspace {
    /// The Sessions panel at the top of the accordion sidebar.
    pub(super) fn sessions_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let heading = ui::section_label(language::text(cx, "sessions.title"));
        let new_label = language::text(cx, "sessions.sidebar.new");
        let new_tip = language::text(cx, "workspace.session.menu.new");
        let switch_tip: SharedString =
            language::text(cx, "workspace.session.selector.tooltip").into();
        let header = h_flex()
            .px_2()
            .pt_2()
            .pb_1()
            .items_center()
            .justify_between()
            .gap_1()
            .min_w_0()
            .child(heading)
            .child(
                ActionButton::new("sidebar-sessions-new")
                    .ghost()
                    .xsmall()
                    .label(new_label)
                    .tooltip(new_tip)
                    .debug_selector(|| "sidebar-sessions-new".into())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_new_session_dialog(window, cx);
                    })),
            );
        let mut list = v_flex().flex_none().gap_px().px_2();
        for (index, name) in self.sessions.iter().enumerate() {
            list = list.child(self.sidebar_session_row(index, name, switch_tip.clone(), cx));
        }
        v_flex()
            .id("sidebar-sessions")
            .debug_selector(|| "sidebar-sessions".into())
            .flex_none()
            .gap_px()
            .child(header)
            .child(list)
            .into_any_element()
    }

    /// One named session: accent dot and bright name when it is the shown
    /// session, a faint ring and muted name otherwise, with its workspace
    /// count on the right. Clicking switches to it.
    fn sidebar_session_row(
        &self,
        index: usize,
        name: &str,
        tip: SharedString,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = name.eq_ignore_ascii_case(&self.current_session);
        let workspaces = self
            .spaces
            .iter()
            .filter(|space| space.in_session(name))
            .count();
        let row_id = format!("sidebar-session-{index}");
        let debug = row_id.clone();
        let label: SharedString = name.to_string().into();
        let count: SharedString = workspaces.to_string().into();
        let target = name.to_string();
        let dot = div()
            .flex_none()
            .size(rems(6. / 16.))
            .rounded_full()
            .when(active, |d| d.bg(ui::accent()))
            .when(!active, |d| d.border_1().border_color(ui::faint()));
        let dot = if active {
            dot.debug_selector(move || format!("sidebar-session-active-{index}"))
        } else {
            dot
        };
        h_flex()
            .id(SharedString::from(row_id))
            .debug_selector(move || debug.clone())
            .relative()
            .flex_none()
            .w_full()
            .min_w_0()
            .h(rems(26. / 16.))
            .px_1p5()
            .gap_1p5()
            .rounded_md()
            .cursor_pointer()
            .when(active, |d| d.bg(ui::raised()))
            .when(!active, |d| d.hover(|d| d.bg(ui::surface_hover())))
            .when(!self.popups_open(), |d| {
                d.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                let name = target.clone();
                let result = this.switch_session(&name, window, cx);
                this.report_session_result(result, window, cx);
            }))
            .child(
                h_flex()
                    .flex_none()
                    .size(rems(14. / 16.))
                    .justify_center()
                    .child(dot),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(rems(ui::SIDEBAR_TEXT_SIZE / 16.))
                    .font_weight(if active {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if active { ui::fg() } else { ui::muted() })
                    .child(label),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(rems(ui::SIDEBAR_METADATA_SIZE / 16.))
                    .text_color(ui::faint())
                    .child(count),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::component::WindowExt as _;
    use gpui_kit::{Modifiers, TestAppContext, VisualTestContext};

    use super::super::render::tests::drawn_workspaces;
    use super::super::{Space, TabLayout, Workspace};
    use crate::features::session::InertTestBackend;

    fn draw(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| {
            let _ = window.draw(cx);
        });
        cx.run_until_parked();
    }

    fn click(cx: &mut VisualTestContext, selector: &'static str) {
        let at = cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("missing {selector}"))
            .center();
        cx.simulate_click(at, Modifiers::none());
        draw(cx);
    }

    fn top(cx: &mut VisualTestContext, selector: &'static str) -> gpui_kit::Pixels {
        cx.debug_bounds(selector)
            .unwrap_or_else(|| panic!("missing {selector}"))
            .top()
    }

    /// A vertical-tabs workspace with two named sessions: `default` with
    /// workspace A (shown) and `work` with workspace D.
    fn two_sessions(cx: &mut TestAppContext) -> (gpui_kit::Entity<Workspace>, VisualTestContext) {
        let root = std::env::temp_dir();
        let a = Space::new("A".into(), root.clone());
        let mut d = Space::new("D".into(), root);
        d.session = "work".into();
        cx.update(|cx| cx.set_global(InertTestBackend(Default::default())));
        let (workspace, mut cx) = drawn_workspaces(cx, vec![a, d], 0, 1280., 1.);
        cx.update(|window, cx| {
            workspace.update(cx, |ws, cx| {
                ws.set_tab_layout(TabLayout::Vertical, cx);
                let _ = window;
            });
        });
        draw(&mut cx);
        (workspace, cx)
    }

    /// S1/S2/S3: the panel lists every named session above Workspaces with
    /// the active one marked and its workspace count, the workspace-set
    /// selector sits at the bottom, and the compact rail keeps its button.
    #[gpui::test]
    fn sessions_panel_lists_named_sessions_and_relocates_the_selector(cx: &mut TestAppContext) {
        let (workspace, mut cx) = two_sessions(cx);
        workspace.read_with(&cx, |ws, _| {
            assert_eq!(ws.sessions, ["default", "work"]);
            assert_eq!(ws.current_session, "default");
        });
        assert!(cx.debug_bounds("sidebar-sessions").is_some());
        assert!(
            cx.debug_bounds("sidebar-session-active-0").is_some(),
            "the active session carries the accent dot"
        );
        assert!(
            cx.debug_bounds("sidebar-session-active-1").is_none(),
            "only the active session is marked"
        );
        let panel = top(&mut cx, "sidebar-sessions");
        let workspaces = top(&mut cx, "sidebar-workspaces");
        let selector = top(&mut cx, "workspace-session-selector");
        assert!(panel < workspaces, "Sessions is above Workspaces");
        assert!(
            workspaces < selector,
            "the workspace-set selector sits at the bottom"
        );

        // Tightening the sidebar to the rail keeps the session menu reachable.
        cx.update(|_, cx| workspace.update(cx, |ws, cx| ws.set_sidebar_compact(true, cx)));
        draw(&mut cx);
        assert!(cx.debug_bounds("sidebar-sessions").is_none());
        assert!(cx.debug_bounds("compact-session").is_some());
    }

    /// S1/S2: clicking another session row switches to it (showing that
    /// session's workspaces and leaving the other's panes alive), and
    /// "+ new" opens the new-session dialog.
    #[gpui::test]
    fn sessions_panel_switches_sessions_and_opens_the_new_dialog(cx: &mut TestAppContext) {
        let (workspace, mut cx) = two_sessions(cx);
        click(&mut cx, "sidebar-session-1");
        workspace.read_with(&cx, |ws, _| {
            assert_eq!(ws.current_session, "work");
            assert_eq!(ws.visible_space_indexes(), vec![1]);
            assert_eq!(ws.current, 1);
        });
        assert!(cx.debug_bounds("sidebar-session-active-1").is_some());

        click(&mut cx, "sidebar-session-0");
        workspace.read_with(&cx, |ws, _| {
            assert_eq!(ws.current_session, "default");
            assert_eq!(ws.current, 0);
        });

        click(&mut cx, "sidebar-sessions-new");
        let dialog = cx.update(|window, cx| window.has_active_dialog(cx));
        assert!(dialog, "+ new opens the new-session dialog");
    }
}
