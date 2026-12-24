//! The profile list: one row per profile with its default and pin marks and
//! the Claude account Gentle Shell binds it to, the name entry and the New,
//! Duplicate, Rename and Delete buttons.

use crate::shared::button::ActionButton;
use gentle_core::profiles::{PinRead, matching_profiles};
use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::{Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::features::profiles::row::{AccountTone, row_marks};
use crate::features::profiles::{Leave, NameMode, ProfilesView, compact};
use crate::shared::language;
use crate::shared::ui;
use crate::shared::ui::ScrollArea as _;

impl ProfilesView {
    pub(super) fn render_profile_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pin_winner = self.pin_winner();
        let declared = match self.pin.as_ref().map(|p| &p.repo) {
            Some(PinRead::Valid(name)) => Some(name.clone()),
            _ => None,
        };
        let has_selection = self.selected.is_some();
        let count = self.file.profiles.len();
        let compact = self.compact;
        let query = self.profile_search.read(cx).value();
        let matching = matching_profiles(&self.file.profiles, &query);
        let no_match = matching.is_empty() && !query.trim().is_empty();
        v_flex()
            .w(rems(210. / 16.))
            .flex_none()
            .h_full()
            .border_r_1()
            .border_color(ui::border())
            .child(
                h_flex()
                    .pl_4()
                    .pr_2()
                    .pt_3()
                    .pb_1()
                    .gap_2()
                    .child(ui::section_label(language::text(cx, "profiles.list.title")))
                    .child(
                        div()
                            .flex_1()
                            .text_xs()
                            .text_color(ui::faint())
                            .child(count.to_string()),
                    )
                    .child(
                        h_flex()
                            .flex_none()
                            .gap_1()
                            .child(
                                ActionButton::new("profile-compact")
                                    .xsmall()
                                    .ghost()
                                    .selected(compact)
                                    .icon(Icon::new(if compact {
                                        IconName::Rows3
                                    } else {
                                        IconName::Rows2
                                    }))
                                    .tooltip(language::text(
                                        cx,
                                        if compact {
                                            "profiles.list.comfortable"
                                        } else {
                                            "profiles.list.compact"
                                        },
                                    ))
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.toggle_compact(cx)),
                                    ),
                            )
                            .child(
                                ActionButton::new("profile-import")
                                    .xsmall()
                                    .ghost()
                                    .icon(Icon::new(IconName::Download))
                                    .tooltip(language::text(cx, "profiles.list.import"))
                                    .disabled(self.busy)
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.import_profile(cx)),
                                    ),
                            )
                            .child(
                                ActionButton::new("profile-export")
                                    .xsmall()
                                    .ghost()
                                    .icon(Icon::new(IconName::Upload))
                                    .tooltip(language::text(cx, "profiles.list.export"))
                                    .disabled(self.busy || !has_selection)
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.export_profile(cx)),
                                    ),
                            ),
                    ),
            )
            .child(
                h_flex().px_2().pb_1p5().child(
                    ui::field()
                        .flex_1()
                        .min_w_0()
                        .h(rems(30. / 16.))
                        // The field's own Cut/Copy/Paste menu is the only one.
                        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                        .child(Icon::new(IconName::Search).small().text_color(ui::faint()))
                        .child(Input::new(&self.profile_search).appearance(false).small()),
                ),
            )
            .child(
                div()
                    .id("profiles-list")
                    .flex_1()
                    .min_h_0()
                    .scroll_y()
                    .px_2()
                    .pb_2()
                    .child(
                        v_flex()
                            .gap_0p5()
                            .children(matching.into_iter().map(|ix| {
                                let (name, config) = &self.file.profiles[ix];
                                let selected = self.selected.as_deref() == Some(name.as_str());
                                let active = self.file.active.as_deref() == Some(name.as_str());
                                let in_session = self.in_session.as_deref() == Some(name.as_str());
                                let pinned = pin_winner.as_deref() == Some(name.as_str());
                                let is_declared = declared.as_deref() == Some(name.as_str());
                                let roles = config.roles().count();
                                let marks = row_marks(
                                    is_declared,
                                    pinned,
                                    in_session,
                                    active,
                                    self.claude_accounts.as_ref(),
                                    name,
                                );
                                let target = name.clone();
                                let row = if compact {
                                    h_flex()
                                        .id(("profile", ix))
                                        .role(Role::Tab)
                                        .aria_label(SharedString::from(name.clone()))
                                        .aria_selected(selected)
                                        .px_2()
                                        .py_1()
                                        .gap_1p5()
                                        .rounded_lg()
                                        .cursor_pointer()
                                        .when(selected, |d| d.bg(ui::raised()))
                                        .when(!selected, |d| d.hover(|s| s.bg(ui::surface_hover())))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            if this.selected.as_deref() != Some(target.as_str()) {
                                                this.leave(
                                                    Leave::Switch(target.clone()),
                                                    window,
                                                    cx,
                                                );
                                            }
                                        }))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .truncate()
                                                .text_sm()
                                                .text_color(if selected {
                                                    ui::fg()
                                                } else {
                                                    ui::muted()
                                                })
                                                .child(name.clone()),
                                        )
                                        .when(marks.in_session, |d| {
                                            d.child(
                                                Icon::new(IconName::CircleCheck)
                                                    .xsmall()
                                                    .text_color(ui::success()),
                                            )
                                        })
                                        .when(marks.active, |d| {
                                            d.child(
                                                Icon::new(IconName::Star)
                                                    .xsmall()
                                                    .text_color(ui::accent()),
                                            )
                                        })
                                        .when(marks.pinned, |d| {
                                            d.child(
                                                Icon::new(IconName::GitBranch)
                                                    .xsmall()
                                                    .text_color(ui::warning()),
                                            )
                                        })
                                        .when(marks.declared, |d| {
                                            let label =
                                                language::text(cx, "profiles.chip.declared");
                                            let tip = label.clone();
                                            d.child(
                                                div()
                                                    .id(("profile-declared", ix))
                                                    .flex_none()
                                                    .aria_label(label)
                                                    .tooltip(move |window, cx| {
                                                        ui::tooltip(tip.clone()).build(window, cx)
                                                    })
                                                    .child(
                                                        Icon::new(IconName::Bookmark)
                                                            .xsmall()
                                                            .text_color(ui::info()),
                                                    ),
                                            )
                                        })
                                        .when_some(marks.account, |d, account| {
                                            let description = account.description(
                                                &language::text(cx, "profiles.list.claude_account"),
                                                &language::text(
                                                    cx,
                                                    "profiles.chip.account_missing",
                                                ),
                                            );
                                            let color = match account.tone {
                                                AccountTone::Muted => ui::muted(),
                                                AccountTone::Warning => ui::warning(),
                                            };
                                            let tip = description.clone();
                                            d.child(
                                                div()
                                                    .id(("profile-account", ix))
                                                    .flex_none()
                                                    .aria_label(description)
                                                    .tooltip(move |window, cx| {
                                                        ui::tooltip(tip.clone()).build(window, cx)
                                                    })
                                                    .child(
                                                        Icon::new(IconName::User)
                                                            .xsmall()
                                                            .text_color(color),
                                                    ),
                                            )
                                        })
                                        .child(
                                            div()
                                                .flex_none()
                                                .text_xs()
                                                .text_color(ui::faint())
                                                .child(format!(
                                                    "{roles} {}",
                                                    if roles == 1 {
                                                        language::text(cx, "profiles.list.role")
                                                    } else {
                                                        language::text(cx, "profiles.list.roles")
                                                    }
                                                )),
                                        )
                                        .test_support()
                                } else {
                                    v_flex()
                                        .id(("profile", ix))
                                        .role(Role::Tab)
                                        .aria_label(SharedString::from(name.clone()))
                                        .aria_selected(selected)
                                        .px_2()
                                        .py_1p5()
                                        .gap_1()
                                        .rounded_lg()
                                        .cursor_pointer()
                                        .when(selected, |d| d.bg(ui::raised()))
                                        .when(!selected, |d| d.hover(|s| s.bg(ui::surface_hover())))
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            if this.selected.as_deref() != Some(target.as_str()) {
                                                this.leave(
                                                    Leave::Switch(target.clone()),
                                                    window,
                                                    cx,
                                                );
                                            }
                                        }))
                                        .child(
                                            h_flex()
                                                .gap_1p5()
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .truncate()
                                                        .text_sm()
                                                        .text_color(if selected {
                                                            ui::fg()
                                                        } else {
                                                            ui::muted()
                                                        })
                                                        .child(name.clone()),
                                                )
                                                .when(marks.active, |d| {
                                                    d.child(
                                                        Icon::new(IconName::Star)
                                                            .xsmall()
                                                            .text_color(ui::accent()),
                                                    )
                                                })
                                                .when(marks.pinned, |d| {
                                                    d.child(
                                                        Icon::new(IconName::GitBranch)
                                                            .xsmall()
                                                            .text_color(ui::warning()),
                                                    )
                                                }),
                                        )
                                        .child(
                                            h_flex()
                                                .flex_wrap()
                                                .gap_1()
                                                .child(
                                                    div().text_xs().text_color(ui::faint()).child(
                                                        format!(
                                                            "{roles} {}",
                                                            if roles == 1 {
                                                                language::text(
                                                                    cx,
                                                                    "profiles.list.role",
                                                                )
                                                            } else {
                                                                language::text(
                                                                    cx,
                                                                    "profiles.list.roles",
                                                                )
                                                            }
                                                        ),
                                                    ),
                                                )
                                                .when(marks.in_session, |d| {
                                                    d.child(ui::chip(
                                                        language::text(
                                                            cx,
                                                            "profiles.chip.this_session",
                                                        ),
                                                        ui::success(),
                                                    ))
                                                })
                                                .when(marks.active, |d| {
                                                    d.child(ui::chip(
                                                        language::text(cx, "profiles.chip.default"),
                                                        ui::accent(),
                                                    ))
                                                })
                                                .when(marks.pinned, |d| {
                                                    d.child(ui::chip(
                                                        language::text(
                                                            cx,
                                                            "profiles.chip.this_repo",
                                                        ),
                                                        ui::warning(),
                                                    ))
                                                })
                                                .when(marks.declared, |d| {
                                                    d.child(ui::chip(
                                                        language::text(
                                                            cx,
                                                            "profiles.chip.declared",
                                                        ),
                                                        ui::info(),
                                                    ))
                                                }),
                                        )
                                        .when_some(marks.account, |d, account| {
                                            let label =
                                                language::text(cx, "profiles.list.claude_account")
                                                    .replace("{}", &account.name);
                                            let missing = account.tone == AccountTone::Warning;
                                            d.child(
                                                h_flex()
                                                    .min_w_0()
                                                    .gap_1()
                                                    .child(
                                                        div()
                                                            .min_w_0()
                                                            .truncate()
                                                            .text_xs()
                                                            .text_color(ui::muted())
                                                            .child(label),
                                                    )
                                                    .when(missing, |d| {
                                                        d.child(
                                                            ui::chip(
                                                                language::text(
                                                                    cx,
                                                                    "profiles.chip.account_missing",
                                                                ),
                                                                ui::warning(),
                                                            )
                                                            .flex_none(),
                                                        )
                                                    }),
                                            )
                                        })
                                        .test_support()
                                };
                                ui::appear(("profile-in", ix), div().child(row))
                            }))
                            .when(no_match, |d| {
                                d.child(
                                    div()
                                        .px_2()
                                        .py_3()
                                        .text_xs()
                                        .text_color(ui::muted())
                                        .child(language::text(cx, "profiles.list.no_match")),
                                )
                            }),
                    ),
            )
            .child(
                v_flex()
                    .p_2()
                    .gap_2()
                    .border_t_1()
                    .border_color(ui::border())
                    .when_some(self.name_mode, |d, mode| {
                        let title = match mode {
                            NameMode::New => language::text(cx, "profiles.name.new"),
                            NameMode::Duplicate => format!(
                                "{}{}{}",
                                language::text(cx, "profiles.name.duplicate_prefix"),
                                self.selected.as_deref().unwrap_or_default(),
                                language::text(cx, "profiles.name.duplicate_suffix")
                            ),
                            NameMode::Rename => format!(
                                "{}{}{}",
                                language::text(cx, "profiles.name.rename_prefix"),
                                self.selected.as_deref().unwrap_or_default(),
                                language::text(cx, "profiles.name.rename_suffix")
                            ),
                        };
                        d.child(
                            v_flex()
                                .gap_1p5()
                                .child(div().text_xs().text_color(ui::muted()).child(title))
                                .child(
                                    ui::field().child(
                                        Input::new(&self.name_input).appearance(false).small(),
                                    ),
                                )
                                .child(
                                    h_flex()
                                        .gap_1()
                                        .child(
                                            ActionButton::new("name-ok")
                                                .small()
                                                .outline()
                                                .icon(Icon::new(IconName::Check))
                                                .label(language::text(cx, "profiles.name.ok"))
                                                .disabled(self.busy)
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.submit_name(window, cx)
                                                })),
                                        )
                                        .child(
                                            ActionButton::new("name-cancel")
                                                .small()
                                                .label(language::text(cx, "profiles.cancel"))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.name_mode = None;
                                                    cx.notify();
                                                })),
                                        ),
                                ),
                        )
                    })
                    .child(
                        h_flex()
                            .gap_1()
                            .flex_wrap()
                            .child(
                                ActionButton::new("profile-new")
                                    .small()
                                    .icon(Icon::new(IconName::Plus))
                                    .label(language::text(cx, "profiles.list.new"))
                                    .disabled(self.busy)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.leave(Leave::New, window, cx)
                                    })),
                            )
                            .child(div().flex_1())
                            .child(
                                ActionButton::new("profile-duplicate")
                                    .small()
                                    .ghost()
                                    .icon(Icon::new(IconName::Copy))
                                    .tooltip(language::text(cx, "profiles.list.duplicate"))
                                    .disabled(self.busy || !has_selection)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.leave(Leave::Duplicate, window, cx)
                                    })),
                            )
                            .child(
                                ActionButton::new("profile-rename")
                                    .small()
                                    .ghost()
                                    .icon(Icon::new(IconName::Replace))
                                    .tooltip(language::text(cx, "profiles.list.rename"))
                                    .disabled(self.busy || !has_selection)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_name(NameMode::Rename, window, cx)
                                    })),
                            )
                            .child(
                                ActionButton::new("profile-delete")
                                    .small()
                                    .ghost()
                                    .icon(Icon::new(IconName::Trash))
                                    .tooltip(language::text(cx, "profiles.list.delete"))
                                    .disabled(self.busy || !has_selection)
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.request_delete(cx)),
                                    ),
                            ),
                    ),
            )
    }

    /// Switches the list density and saves it; when the save fails the list
    /// stays as it is on disk and the error shows in the status line.
    fn toggle_compact(&mut self, cx: &mut Context<Self>) {
        match crate::shared::themes::store_path() {
            Some(path) => {
                self.toggle_compact_with(|compact| compact::write_compact(&path, compact), cx)
            }
            None => {
                // No app data dir: nothing to save to, keep the choice for
                // the rest of the run.
                let compact = !self.compact;
                compact::remember(compact);
                self.compact = compact;
            }
        }
        cx.notify();
    }

    /// Toggles the density with `save`: on success the new density, on
    /// failure the previous one and the error in the status line (`say`),
    /// never the fatal `error` that would replace the list and hide the
    /// footer with Retry.
    pub(in crate::features::profiles) fn toggle_compact_with(
        &mut self,
        save: impl FnOnce(bool) -> std::io::Result<()>,
        cx: &mut Context<Self>,
    ) {
        let failure = language::text(cx, "profiles.error.compact_save");
        match compact::save_toggle(self.compact, save) {
            Ok(compact) => {
                self.compact = compact;
                // A save that works clears an earlier compact-save failure,
                // and only that: any other message stays.
                let stale = self.status.as_ref().is_some_and(|(text, tone)| {
                    *tone == crate::features::profiles::Tone::Bad
                        && text.starts_with(&format!("{failure}: "))
                });
                if stale {
                    self.status = None;
                }
            }
            Err((compact, err)) => {
                self.compact = compact;
                self.say(
                    format!("{failure}: {err}"),
                    crate::features::profiles::Tone::Bad,
                );
            }
        }
    }
}
