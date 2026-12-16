//! Quitting (⌘Q / Ctrl+Q, the menu, the window's close button) asks first
//! when it would interrupt work ([`Running`]): agents at work or waiting
//! for an answer, subagents, background jobs, commands running in
//! terminals, unsaved files. An agent at work or waiting in this machine's
//! server keeps running without the app: the question says so, and where
//! to stop it. Otherwise the app quits at once, as before. The question
//! offers "Don't ask again" ([`QuitAsk`], `quitAsk` in the app's
//! `settings.json`), and Configuration can bring it back.

use std::cell::Cell;

use gentle_core::quit::{QuitAsk, Running};
use gpui_kit::component::checkbox::Checkbox;

use crate::features::terminal::TerminalView;

use super::*;
use crate::shared::{language, themes};

/// The question is up: another ⌘Q doesn't stack a second one.
struct Asking(bool);

impl Global for Asking {}

/// The quit-warning choice in force.
struct Choice(QuitAsk);

impl Global for Choice {}

/// Read the saved choice.
pub(crate) fn init(cx: &mut App) {
    let saved = themes::store_path()
        .and_then(|path| themes::read_key(&path, QuitAsk::SETTINGS_KEY))
        .map(|value| QuitAsk::from_json(&value))
        .unwrap_or_default();
    cx.set_global(Choice(saved));
}

pub(crate) fn choice(cx: &App) -> QuitAsk {
    cx.try_global::<Choice>()
        .map_or_else(QuitAsk::default, |choice| choice.0)
}

/// Choose and save. Written at once (a click, a small file): background
/// writes could land out of order and keep an older choice.
pub(crate) fn set_choice(choice: QuitAsk, cx: &mut App) {
    cx.set_global(Choice(choice));
    let Some(path) = themes::store_path() else {
        return;
    };
    if let Err(err) = themes::write_key(&path, QuitAsk::SETTINGS_KEY, choice.to_json()) {
        eprintln!("gentle-shell-gpui: could not save whether quitting asks first: {err}");
    }
}

impl Workspace {
    /// What quitting now would interrupt or lose, in every workspace.
    fn running_work(&self, cx: &App) -> Running {
        let mut running = Running::default();
        if self
            .floating_terminal
            .as_ref()
            .is_some_and(|float| float.view.read(cx).running_command())
        {
            running.terminals += 1;
        }
        for (id, pane) in &self.panes {
            if pane
                .item
                .unsaved
                .as_ref()
                .is_some_and(|unsaved| unsaved(cx))
            {
                running.unsaved += 1;
            }
            if let Ok(terminal) = pane.item.view.clone().downcast::<TerminalView>()
                && terminal.read(cx).running_command()
            {
                running.terminals += 1;
            }
            // A canvas's agent floats in it instead of being the pane's.
            let agent = pane.session.clone().or_else(|| {
                self.canvas_view(*id)
                    .and_then(|canvas| canvas.read(cx).agent_session())
            });
            if let Some(agent) = agent {
                let agent = agent.read(cx);
                let busy = agent.needs_you() || agent.is_running() || agent.is_running_shell();
                if agent.served().is_some() {
                    // It goes on in the server.
                    running.continuing += usize::from(busy);
                } else {
                    if agent.needs_you() {
                        running.agents_waiting += 1;
                    } else if busy {
                        running.agents_working += 1;
                    }
                    let resources = agent.resources();
                    running.subagents += resources.agents_running;
                    running.jobs += resources.jobs_running;
                }
            }
        }
        running
    }

    /// Quit now, or ask first when that would interrupt work.
    pub fn request_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.may_close(window, cx) {
            cx.quit();
        }
    }

    /// The window's close button: whether it may close now (and the app
    /// quit). When work would stop it asks instead, and quits on
    /// "Quit anyway"; when only agents in the server go on, it says so and
    /// quits on "Quit".
    pub fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !choice(cx).asks() {
            return true;
        }
        let running = self.running_work(cx);
        let Some(description) = running.warning() else {
            return true;
        };
        let (ok, variant) = if running.interrupts() {
            ("workspace.quit.ok", ButtonVariant::Danger)
        } else {
            ("workspace.quit.ok_continuing", ButtonVariant::Primary)
        };
        let asking = cx.try_global::<Asking>().is_some_and(|asking| asking.0);
        // A question closed by something other than its buttons left the
        // flag set: no dialog up means it isn't asking any more.
        if asking && window.has_active_dialog(cx) {
            return false;
        }
        cx.set_global(Asking(true));
        let remember = Rc::new(Cell::new(false));
        window.open_alert_dialog(cx, move |alert, _, cx| {
            let (tick, on_ok_remember) = (remember.clone(), remember.clone());
            alert
                .bg(ui::popover_bg())
                .title(language::text(cx, "workspace.quit.title"))
                .description(description.clone())
                .child(
                    div().pt_2().child(
                        Checkbox::new("quit-remember")
                            .small()
                            .checked(remember.get())
                            .label(language::text(cx, "workspace.quit.remember"))
                            .on_click(move |checked: &bool, window, _| {
                                tick.set(*checked);
                                window.refresh();
                            }),
                    ),
                )
                .ok_text(language::text(cx, ok))
                .ok_variant(variant)
                .show_cancel(true)
                .on_ok(move |_, _, cx| {
                    if on_ok_remember.get() {
                        set_choice(QuitAsk::Never, cx);
                    }
                    cx.quit();
                    true
                })
                .on_close(|_, _, cx| cx.set_global(Asking(false)))
        });
        false
    }
}
