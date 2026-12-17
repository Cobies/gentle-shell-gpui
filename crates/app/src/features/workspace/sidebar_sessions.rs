//! The horizontal sessions bar: the topmost row of the window, above the
//! title bar, in every layout. Every visible named session (the herdr-style
//! workspace sets) is a chip with its name and workspace count; the active
//! one wears the accent, clicking another switches to it (the other
//! session's panes and agents stay alive), "+ new" opens the new-session
//! dialog and the menu button opens the session menu (visible sessions,
//! hidden sessions with an Eye icon, New / Rename / Delete / Hide). Each
//! chip carries a hide × while more than one session is visible.

use crate::shared::button::ActionButton;

use super::render::SESSIONS_BAR_HEIGHT;
use super::*;
use crate::shared::language;

/// While a screen is open, an invisible cover over the bar keeps it from
/// taking clicks, hover or scroll, as the title bar's cover does.
fn sessions_bar_cover() -> impl IntoElement {
    div()
        .id("sessions-bar-cover")
        .debug_selector(|| "sessions-bar-cover".into())
        .absolute()
        .inset_0()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_scroll(|_, _, cx| cx.stop_propagation())
}

impl Workspace {
    /// The full-width horizontal sessions bar above the title bar. Chips take
    /// the flexible space and scroll sideways when narrow; "+ new" and the
    /// menu button never shrink out of the bar.
    pub(super) fn sessions_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let visible: Vec<String> = self.visible_sessions().into_iter().cloned().collect();
        let can_hide = visible.len() > 1;
        let switch_tip: SharedString =
            language::text(cx, "workspace.session.selector.tooltip").into();
        let hide_tip: SharedString = language::text(cx, "workspace.session.hide_tip").into();
        let new_label = language::text(cx, "sessions.sidebar.new");
        let new_tip = language::text(cx, "workspace.session.menu.new");
        let menu_tip = language::text(cx, "sessions.bar.menu_tip");
        let mut chips = h_flex()
            .id("sessions-bar-chips")
            .debug_selector(|| "sessions-bar-chips".into())
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_1()
            .overflow_x_scroll();
        for (index, name) in visible.iter().enumerate() {
            chips = chips.child(self.sessions_bar_chip(
                index,
                name,
                can_hide,
                switch_tip.clone(),
                hide_tip.clone(),
                cx,
            ));
        }
        let actions = h_flex()
            .flex_none()
            .items_center()
            .gap_1()
            .child(
                ActionButton::new("sessions-bar-new")
                    .ghost()
                    .xsmall()
                    .label(new_label)
                    .tooltip(new_tip)
                    .debug_selector(|| "sessions-bar-new".into())
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_new_session_dialog(window, cx);
                    })),
            )
            .child(
                ActionButton::new("sessions-bar-menu")
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(IconName::Ellipsis))
                    .tooltip(menu_tip)
                    .debug_selector(|| "sessions-bar-menu".into())
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                        this.open_session_menu(event.position(), window, cx);
                    })),
            );
        let bar = h_flex()
            .id("sessions-bar")
            .debug_selector(|| "sessions-bar".into())
            .relative()
            .flex_none()
            .w_full()
            .h(rems(SESSIONS_BAR_HEIGHT / 16.))
            .px_2()
            .gap_2()
            .items_center()
            .bg(ui::panel())
            .child(chips)
            .child(actions);
        if self.overlay.is_some() {
            bar.child(sessions_bar_cover()).into_any_element()
        } else {
            bar.into_any_element()
        }
    }

    /// One visible named session: accent dot and bright name when it is the
    /// shown session, a faint ring and muted name otherwise, with its
    /// workspace count and a hide × on the right. Clicking switches to it.
    fn sessions_bar_chip(
        &self,
        index: usize,
        name: &str,
        can_hide: bool,
        tip: SharedString,
        hide_tip: SharedString,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = name.eq_ignore_ascii_case(&self.current_session);
        let workspaces = self
            .spaces
            .iter()
            .filter(|space| space.in_session(name))
            .count();
        let chip_id = format!("sessions-bar-session-{index}");
        let chip_debug = chip_id.clone();
        let label: SharedString = name.to_string().into();
        let count: SharedString = workspaces.to_string().into();
        let target = name.to_string();
        let hide_name = name.to_string();
        let hide_id = format!("sessions-bar-session-hide-{index}");
        let hide_debug = hide_id.clone();
        let dot = div()
            .flex_none()
            .size(rems(6. / 16.))
            .rounded_full()
            .when(active, |d| d.bg(ui::accent()))
            .when(!active, |d| d.border_1().border_color(ui::faint()));
        let dot = if active {
            dot.debug_selector(move || format!("sessions-bar-session-active-{index}"))
        } else {
            dot
        };
        let mut chip = h_flex()
            .id(SharedString::from(chip_id))
            .debug_selector(move || chip_debug.clone())
            .relative()
            .flex_none()
            .h(rems(26. / 16.))
            .px_1p5()
            .gap_1p5()
            .rounded_md()
            .cursor_pointer()
            .occlude()
            .when(active, |d| d.bg(ui::raised()))
            .when(!active, |d| d.hover(|d| d.bg(ui::surface_hover())))
            .when(!self.popups_open(), |d| {
                d.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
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
            );
        if can_hide {
            chip = chip.child(
                div()
                    .id(SharedString::from(hide_id))
                    .debug_selector(move || hide_debug.clone())
                    .flex_none()
                    .size(rems(18. / 16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .text_color(ui::faint())
                    .hover(|s| s.bg(ui::surface_hover()).text_color(ui::fg()))
                    .tooltip(move |window, cx| Tooltip::new(hide_tip.clone()).build(window, cx))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        let name = hide_name.clone();
                        let result = this.hide_session(&name, window, cx);
                        this.report_session_result(result, window, cx);
                    }))
                    .child(Icon::new(IconName::X).xsmall()),
            );
        }
        chip.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::component::WindowExt as _;
    use gpui_kit::{Modifiers, Pixels, TestAppContext, VisualTestContext, px};

    use super::super::render::SESSIONS_BAR_HEIGHT;
    use super::super::render::tests::drawn_workspaces;
    use super::super::tab_panel::tests::space_with;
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

    fn top(cx: &mut VisualTestContext, selector: &'static str) -> Pixels {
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

    /// The same two sessions, each with a terminal tab that can be built.
    fn two_sessions_with_panes(
        cx: &mut TestAppContext,
    ) -> (gpui_kit::Entity<Workspace>, VisualTestContext) {
        let a = space_with("A", &[1]);
        let mut d = space_with("D", &[2]);
        d.session = "work".into();
        cx.update(|cx| cx.set_global(InertTestBackend(Default::default())));
        let (workspace, mut cx) = drawn_workspaces(cx, vec![a, d], 0, 1280., 1.);
        cx.update(|window, cx| {
            workspace.update(cx, |ws, cx| {
                ws.set_tab_layout(TabLayout::Vertical, cx);
                ws.activate(0, window, cx);
            });
        });
        draw(&mut cx);
        (workspace, cx)
    }

    /// S1/S3/S4: the bar is the topmost row above the title bar, lists every
    /// visible session with the active one marked, and hides the × on the
    /// last visible session.
    #[gpui::test]
    fn sessions_bar_sits_above_the_title_bar_with_the_active_session_marked(
        cx: &mut TestAppContext,
    ) {
        let (workspace, mut cx) = two_sessions(cx);
        workspace.read_with(&cx, |ws, _| {
            assert_eq!(ws.sessions, ["default", "work"]);
            assert_eq!(ws.current_session, "default");
        });
        let bar = cx.debug_bounds("sessions-bar").expect("the bar is drawn");
        assert_eq!(bar.top(), px(0.), "the bar is the topmost row");
        assert_eq!(bar.size.height, px(SESSIONS_BAR_HEIGHT));
        let title = cx
            .debug_bounds("title-bar-actions")
            .expect("the title bar is drawn");
        assert!(
            bar.bottom() <= title.top(),
            "the bar sits above the title bar: bar={bar:?} title={title:?}"
        );
        assert!(cx.debug_bounds("sessions-bar-session-0").is_some());
        assert!(cx.debug_bounds("sessions-bar-session-1").is_some());
        assert!(
            cx.debug_bounds("sessions-bar-session-active-0").is_some(),
            "the active session carries the accent dot"
        );
        assert!(
            cx.debug_bounds("sessions-bar-session-active-1").is_none(),
            "only the active session is marked"
        );
        assert!(cx.debug_bounds("sessions-bar-new").is_some());
        assert!(cx.debug_bounds("sessions-bar-menu").is_some());
        assert!(cx.debug_bounds("sessions-bar-session-hide-0").is_some());
        assert!(cx.debug_bounds("sessions-bar-session-hide-1").is_some());
    }

    /// S1/S3/S4: the bar stays visible with horizontal tabs, vertical tabs,
    /// the compact rail and the hidden sidebar, always above the title bar.
    #[gpui::test]
    fn sessions_bar_shows_in_every_layout(cx: &mut TestAppContext) {
        let root = std::env::temp_dir();
        let a = Space::new("A".into(), root.clone());
        let mut d = Space::new("D".into(), root);
        d.session = "work".into();
        cx.update(|cx| cx.set_global(InertTestBackend(Default::default())));
        let (workspace, mut cx) = drawn_workspaces(cx, vec![a, d], 0, 1280., 1.);
        assert!(cx.debug_bounds("sessions-bar").is_some(), "horizontal tabs");
        assert!(
            cx.debug_bounds("sessions-bar").unwrap().bottom() <= top(&mut cx, "title-bar-actions")
        );
        cx.update(|window, cx| {
            workspace.update(cx, |ws, cx| ws.set_tab_layout(TabLayout::Vertical, cx));
            let _ = window;
        });
        draw(&mut cx);
        assert!(cx.debug_bounds("sessions-bar").is_some(), "vertical tabs");
        cx.update(|_, cx| workspace.update(cx, |ws, cx| ws.set_sidebar_compact(true, cx)));
        draw(&mut cx);
        assert!(cx.debug_bounds("sessions-bar").is_some(), "compact rail");
        cx.update(|_, cx| {
            workspace.update(cx, |ws, _| ws.tabs_sidebar_hidden = true);
        });
        draw(&mut cx);
        assert!(cx.debug_bounds("sessions-bar").is_some(), "hidden sidebar");
    }

    /// S1/S2: clicking a chip switches sessions; its workspaces follow while
    /// the other session's panes stay alive.
    #[gpui::test]
    fn sessions_bar_switches_sessions_and_keeps_other_panes_alive(cx: &mut TestAppContext) {
        let (workspace, mut cx) = two_sessions_with_panes(cx);
        let default_pane = workspace.read_with(&cx, |ws, _| {
            ws.tab()
                .expect("the default session's tab")
                .leaves()
                .into_iter()
                .next()
                .expect("a built pane")
        });
        workspace.read_with(&cx, |ws, _| {
            assert!(ws.panes.contains_key(&default_pane));
        });

        click(&mut cx, "sessions-bar-session-1");
        workspace.read_with(&cx, |ws, _| {
            assert_eq!(ws.current_session, "work");
            assert_eq!(ws.visible_space_indexes(), vec![1]);
            assert_eq!(ws.current, 1);
            assert!(ws.panes.contains_key(&default_pane));
            let work_pane = ws
                .tab()
                .expect("the work session's tab")
                .leaves()
                .into_iter()
                .next()
                .expect("a built pane");
            assert_ne!(work_pane, default_pane);
            assert!(ws.panes.contains_key(&work_pane));
        });
        assert!(cx.debug_bounds("sessions-bar-session-active-1").is_some());
        assert!(cx.debug_bounds("sessions-bar-session-active-0").is_none());

        click(&mut cx, "sessions-bar-session-0");
        workspace.read_with(&cx, |ws, _| {
            assert_eq!(ws.current_session, "default");
            assert_eq!(ws.visible_space_indexes(), vec![0]);
            assert_eq!(ws.current, 0);
            assert_eq!(ws.panes.len(), 2, "both sessions' panes stay alive");
            assert!(ws.panes.contains_key(&default_pane));
        });
    }

    /// S1: "+ new" opens the new-session dialog.
    #[gpui::test]
    fn sessions_bar_new_opens_the_new_session_dialog(cx: &mut TestAppContext) {
        let (_workspace, mut cx) = two_sessions(cx);
        click(&mut cx, "sessions-bar-new");
        let dialog = cx.update(|window, cx| window.has_active_dialog(cx));
        assert!(dialog, "+ new opens the new-session dialog");
    }

    /// S1/L2: the menu button opens the session menu.
    #[gpui::test]
    fn sessions_bar_menu_opens_the_session_menu(cx: &mut TestAppContext) {
        let (workspace, mut cx) = two_sessions(cx);
        click(&mut cx, "sessions-bar-menu");
        workspace.read_with(&cx, |ws, _| {
            assert!(ws.popups_open(), "the session menu is open");
        });
    }

    /// S2: hiding a chip removes it from the bar, hiding the shown session
    /// switches to another visible one, the last visible one is refused, and
    /// showing brings it back.
    #[gpui::test]
    fn hiding_a_chip_removes_it_and_showing_brings_it_back(cx: &mut TestAppContext) {
        let (workspace, mut cx) = two_sessions(cx);

        // Hide the inactive session: it leaves the bar, nothing switches.
        click(&mut cx, "sessions-bar-session-hide-1");
        workspace.read_with(&cx, |ws, _| {
            assert_eq!(ws.hidden_sessions, ["work"]);
            assert_eq!(ws.current_session, "default");
            assert_eq!(ws.visible_sessions(), vec!["default"]);
        });
        assert!(cx.debug_bounds("sessions-bar-session-1").is_none());
        assert!(
            cx.debug_bounds("sessions-bar-session-hide-0").is_none(),
            "the last visible session offers no hide button"
        );

        // Showing it brings it back as the shown session.
        let shown = cx.update(|window, cx| {
            workspace.update(cx, |ws, cx| ws.show_session("work", window, cx))
        });
        assert!(shown.is_ok(), "{shown:?}");
        draw(&mut cx);
        workspace.read_with(&cx, |ws, _| {
            assert!(ws.hidden_sessions.is_empty());
            assert_eq!(ws.current_session, "work");
        });
        assert!(cx.debug_bounds("sessions-bar-session-active-1").is_some());

        // Hiding the shown session switches to the other visible one.
        click(&mut cx, "sessions-bar-session-hide-1");
        workspace.read_with(&cx, |ws, _| {
            assert_eq!(ws.hidden_sessions, ["work"]);
            assert_eq!(ws.current_session, "default");
            assert_eq!(ws.visible_sessions(), vec!["default"]);
        });
        // The last visible session can't be hidden.
        let refused = cx.update(|window, cx| {
            workspace.update(cx, |ws, cx| ws.hide_session("default", window, cx))
        });
        assert!(refused.is_err(), "the last visible session stays");
        workspace.read_with(&cx, |ws, _| {
            assert_eq!(ws.visible_sessions(), vec!["default"]);
        });
    }

    /// S4: while a screen is open the cover over the bar blocks its chips, and
    /// closing it makes the bar answer again.
    #[gpui::test]
    fn an_overlay_covers_the_sessions_bar(cx: &mut TestAppContext) {
        let (workspace, mut cx) = two_sessions(cx);
        cx.update(|window, cx| {
            workspace.update(cx, |ws, cx| ws.open_docs(window, cx));
        });
        draw(&mut cx);
        assert!(
            cx.debug_bounds("sessions-bar-cover").is_some(),
            "the overlay covers the bar"
        );
        click(&mut cx, "sessions-bar-session-1");
        workspace.read_with(&cx, |ws, _| {
            assert_eq!(
                ws.current_session, "default",
                "a chip under a screen takes no click"
            );
        });

        cx.update(|window, cx| {
            workspace.update(cx, |ws, cx| ws.close_overlay(window, cx));
        });
        draw(&mut cx);
        click(&mut cx, "sessions-bar-session-1");
        workspace.read_with(&cx, |ws, _| {
            assert_eq!(ws.current_session, "work");
        });
    }

    /// S4: on narrow windows the chips yield and scroll while "+ new" and the
    /// menu button stay whole inside the bar.
    #[gpui::test]
    fn sessions_bar_actions_stay_whole_in_narrow_windows(cx: &mut TestAppContext) {
        let mut spaces = Vec::new();
        for index in 0..8 {
            let mut space = Space::new(format!("Workspace {index}"), std::env::temp_dir());
            space.session = format!("A long session name {index}");
            spaces.push(space);
        }
        cx.update(|cx| cx.set_global(InertTestBackend(Default::default())));
        let (_workspace, mut cx) = drawn_workspaces(cx, spaces, 0, 720., 1.);
        let window = cx.update(|window, _| window.viewport_size());
        for selector in ["sessions-bar", "sessions-bar-new", "sessions-bar-menu"] {
            let bounds = cx
                .debug_bounds(selector)
                .unwrap_or_else(|| panic!("missing {selector}"));
            assert!(bounds.size.width > px(0.), "{selector} has no width");
            assert!(
                bounds.left() >= px(0.) && bounds.right() <= window.width,
                "{selector} at {bounds:?} is cut off in a {window:?} window"
            );
        }
    }
}
