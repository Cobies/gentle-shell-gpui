//! The session selector in the vertical navigator and its menu, plus the
//! new/rename/delete session dialogs shared with the palette.

use super::*;
use crate::shared::language;

impl Workspace {
    /// The session selector row above the Workspaces heading in the expanded
    /// navigator.
    pub(super) fn session_selector(&self, cx: &mut Context<Self>) -> AnyElement {
        let tip: SharedString = language::text(cx, "workspace.session.selector.tooltip").into();
        let label: SharedString = language::text(cx, "workspace.session.selector.label")
            .replace("{}", &self.current_session)
            .into();
        let full: SharedString = self.current_session.clone().into();
        h_flex()
            .px_2()
            .pt_2()
            .pb_1()
            .child(
                h_flex()
                    .id("workspace-session-selector")
                    .debug_selector(|| "workspace-session-selector".into())
                    .flex_1()
                    .min_w_0()
                    .h(rems(26. / 16.))
                    .px_1p5()
                    .gap_1p5()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|d| d.bg(ui::surface_hover()))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                        this.open_session_menu(event.position(), window, cx);
                    }))
                    .child(Icon::new(IconName::Layers).xsmall().text_color(ui::muted()))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_size(rems(ui::SIDEBAR_TEXT_SIZE / 16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(ui::fg())
                            .child(label),
                    )
                    .child(
                        Icon::new(IconName::ChevronDown)
                            .xsmall()
                            .text_color(ui::faint()),
                    )
                    .tooltip(move |window, cx| {
                        Tooltip::new(format!("{tip}\n{full}")).build(window, cx)
                    }),
            )
            .into_any_element()
    }

    /// The compact rail's minimal entry to the same session menu.
    pub(super) fn compact_session_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let tip: SharedString = language::text(cx, "workspace.session.selector.compact_tip")
            .replace("{}", &self.current_session)
            .into();
        h_flex()
            .id("compact-session")
            .debug_selector(|| "compact-session".into())
            .size(rems(28. / 16.))
            .flex_none()
            .justify_center()
            .rounded_md()
            .cursor_pointer()
            .hover(|d| d.bg(ui::surface_hover()))
            .when(!self.popups_open(), |d| {
                d.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            })
            .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                this.open_session_menu(event.position(), window, cx);
            }))
            .child(Icon::new(IconName::Layers).small().text_color(ui::muted()))
    }

    /// Open the session selector menu: every session (active one checked),
    /// then New, Rename and Delete.
    pub(super) fn open_session_menu(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let weak = cx.entity().downgrade();
        let current = self.current_session.clone();
        let sessions: Vec<String> = self.visible_sessions().into_iter().cloned().collect();
        let hidden: Vec<String> = self
            .sessions
            .iter()
            .filter(|name| gentle_core::workspace_sessions::is_hidden(&self.hidden_sessions, name))
            .cloned()
            .collect();
        let can_delete = self.sessions.len() > 1;
        let can_hide = sessions.len() > 1;
        self.open_owned_menu(
            "workspace-session-menu",
            position,
            move |menu, window, cx| {
                let mut menu = menu.min_w(rems(200. / 16.).to_pixels(window.rem_size()));
                for label in sessions {
                    let weak = weak.clone();
                    let name = label.clone();
                    let active = name.eq_ignore_ascii_case(&current);
                    menu = menu.item(
                        PopupMenuItem::new(name.clone())
                            .icon(Icon::new(IconName::Layers))
                            .checked(active)
                            .on_click(move |_, window, cx| {
                                let name = name.clone();
                                let _ = weak.update(cx, |this, cx| {
                                    let result = this.switch_session(&name, window, cx);
                                    this.report_session_result(result, window, cx);
                                });
                            }),
                    );
                }
                if !hidden.is_empty() {
                    for label in hidden {
                        let weak = weak.clone();
                        let name = label.clone();
                        menu = menu.item(
                            PopupMenuItem::new(name.clone())
                                .icon(Icon::new(IconName::Eye))
                                .on_click(move |_, window, cx| {
                                    let name = name.clone();
                                    let _ = weak.update(cx, |this, cx| {
                                        let result = this.show_session(&name, window, cx);
                                        this.report_session_result(result, window, cx);
                                    });
                                }),
                        );
                    }
                    menu = menu.separator();
                }
                let new = weak.clone();
                let rename = weak.clone();
                let delete = weak.clone();
                let hide = weak.clone();
                let rename_name = current.clone();
                let delete_name = current.clone();
                let hide_name = current.clone();
                menu.separator()
                    .item(
                        PopupMenuItem::new(language::text(cx, "workspace.session.menu.new"))
                            .icon(Icon::new(IconName::Plus))
                            .on_click(move |_, window, cx| {
                                let _ = new.update(cx, |this, cx| {
                                    this.close_menu(window, cx);
                                    this.open_new_session_dialog(window, cx);
                                });
                            }),
                    )
                    .item(
                        PopupMenuItem::new(language::text(cx, "workspace.session.menu.rename"))
                            .icon(Icon::new(IconName::Pencil))
                            .on_click(move |_, window, cx| {
                                let name = rename_name.clone();
                                let _ = rename.update(cx, |this, cx| {
                                    this.close_menu(window, cx);
                                    this.open_rename_session_dialog(name, window, cx);
                                });
                            }),
                    )
                    .item(
                        PopupMenuItem::new(language::text(cx, "workspace.session.menu.delete"))
                            .icon(Icon::new(IconName::Trash))
                            .disabled(!can_delete)
                            .on_click(move |_, window, cx| {
                                let name = delete_name.clone();
                                let _ = delete.update(cx, |this, cx| {
                                    this.close_menu(window, cx);
                                    this.confirm_delete_session(name, window, cx);
                                });
                            }),
                    )
                    .item(
                        PopupMenuItem::new(language::text(cx, "workspace.session.menu.hide"))
                            .icon(Icon::new(IconName::EyeOff))
                            .disabled(!can_hide)
                            .on_click(move |_, window, cx| {
                                let name = hide_name.clone();
                                let _ = hide.update(cx, |this, cx| {
                                    this.close_menu(window, cx);
                                    let result = this.hide_session(&name, window, cx);
                                    this.report_session_result(result, window, cx);
                                });
                            }),
                    )
            },
            window,
            cx,
        );
    }

    /// Report a session operation's error through the window's notification
    /// center; returns whether it succeeded.
    pub(super) fn report_session_result(
        &mut self,
        result: Result<(), String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match result {
            Ok(()) => true,
            Err(message) => {
                window.push_notification(Notification::error(message), cx);
                false
            }
        }
    }

    /// A small dialog asking for a new session's name.
    pub(super) fn open_new_session_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = language::text(cx, "workspace.session.new.placeholder");
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let title = language::text(cx, "workspace.session.new.title");
        let ok_text = language::text(cx, "workspace.session.new.ok");
        let this = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, window, cx| {
            let focus = input.clone();
            window.defer(cx, move |window, cx| {
                focus.update(cx, |state, cx| state.focus(window, cx));
            });
            let this = this.clone();
            let field = input.clone();
            alert
                .title(title.clone())
                .child(
                    ui::field()
                        .mt_2()
                        .w_full()
                        .child(Input::new(&input).appearance(false)),
                )
                .ok_text(ok_text.clone())
                .show_cancel(true)
                .on_ok(move |_, window, cx| {
                    let name = field.read(cx).value().trim().to_string();
                    let mut ok = false;
                    let _ = this.update(cx, |this, cx| {
                        let result = this.create_session(&name, window, cx);
                        ok = this.report_session_result(result, window, cx);
                    });
                    ok
                })
        });
    }

    /// A small dialog prefilled to rename the active session.
    pub(super) fn open_rename_session_dialog(
        &mut self,
        old: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let placeholder = language::text(cx, "workspace.session.rename.placeholder");
        let value = old.clone();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(value)
                .placeholder(placeholder)
        });
        let title = language::text(cx, "workspace.session.rename.title");
        let ok_text = language::text(cx, "workspace.session.rename.ok");
        let this = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, window, cx| {
            let focus = input.clone();
            window.defer(cx, move |window, cx| {
                focus.update(cx, |state, cx| {
                    state.focus(window, cx);
                    state.select_all(window, cx);
                });
            });
            let this = this.clone();
            let field = input.clone();
            let old = old.clone();
            alert
                .title(title.clone())
                .child(
                    ui::field()
                        .mt_2()
                        .w_full()
                        .child(Input::new(&input).appearance(false)),
                )
                .ok_text(ok_text.clone())
                .show_cancel(true)
                .on_ok(move |_, window, cx| {
                    let new = field.read(cx).value().trim().to_string();
                    let mut ok = false;
                    let _ = this.update(cx, |this, cx| {
                        let result = this.rename_session(&old, &new, cx);
                        ok = this.report_session_result(result, window, cx);
                    });
                    ok
                })
        });
    }

    /// Ask before deleting session `name`: its workspaces and tabs close.
    pub(super) fn confirm_delete_session(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title = format!(
            "{} \u{201c}{name}\u{201d}?",
            language::text(cx, "workspace.session.delete.title.prefix")
        );
        let description = language::text(cx, "workspace.session.delete.why");
        let ok_text = language::text(cx, "workspace.session.delete.ok");
        let this = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let this = this.clone();
            let name = name.clone();
            alert
                .title(title.clone())
                .description(description.clone())
                .ok_text(ok_text.clone())
                .ok_variant(ButtonVariant::Danger)
                .show_cancel(true)
                .on_ok(move |_, window, cx| {
                    let name = name.clone();
                    let _ = this.update(cx, |this, cx| {
                        let result = this.delete_session(&name, window, cx);
                        this.report_session_result(result, window, cx);
                    });
                    true
                })
        });
    }
}
