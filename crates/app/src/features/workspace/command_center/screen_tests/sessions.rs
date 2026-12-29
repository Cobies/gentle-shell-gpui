//! The Command center is of the active named session: the sessions of its
//! workspaces, the places for a new one there, and the entry's count.

use super::new_session::{HERE, IN_B};
use super::*;

/// Move B, with tab 21 ("Three"), to the named session "work"; A, with tabs
/// 11 and 12 ("One" and "Two"), stays in the active "default" session.
fn b_in_work(home: &mut Home) {
    act(&home.workspace, &mut home.cx, |ws, _, cx| {
        ws.spaces[1].session = "work".into();
        ws.sessions = vec!["default".into(), "work".into()];
        cx.notify();
    });
    home.redraw();
}

#[gpui::test]
fn the_command_center_only_shows_the_active_sessions_workspaces(cx: &mut TestAppContext) {
    let mut home = Home::new(cx);
    home.ask(TWO, "t", confirm());
    home.ask(THREE, "h", confirm());
    home.redraw();
    // One session: every workspace of it is listed, as before.
    assert_eq!(
        home.labels("command-center-card"),
        [
            "1. Two, needs you, A",
            "2. Three, needs you, B",
            "One, idle, A"
        ]
    );

    b_in_work(&mut home);
    assert_eq!(
        home.labels("command-center-card"),
        ["1. Two, needs you, A", "One, idle, A"],
        "only the active session's workspace and its sessions"
    );
    home.new_session();
    assert!(home.shows(HERE));
    assert!(!home.shows(IN_B), "B belongs to another session");
    home.quiet_about("New session in B");
    home.click(HERE);
    home.redraw();
    assert_eq!(home.talks_to(), "New session in A");

    // Switched, it is the other session's screen.
    act(&home.workspace, &mut home.cx, |ws, window, cx| {
        ws.switch_session("work", window, cx).unwrap();
    });
    home.back_home();
    home.redraw();
    assert_eq!(
        home.labels("command-center-card"),
        ["1. Three, needs you, B"]
    );
    home.new_session();
    assert!(home.shows(HERE));
    assert!(!home.shows(IN_B));
    home.quiet_about("New session in A");
    home.click(HERE);
    home.redraw();
    assert_eq!(home.talks_to(), "New session in B");
}

#[gpui::test]
fn the_entry_counts_only_the_active_sessions_sessions(cx: &mut TestAppContext) {
    let mut home = Home::new(cx);
    b_in_work(&mut home);
    home.ask(THREE, "h", confirm());
    home.redraw();
    assert_eq!(
        super::super::tests::entry(&mut home.cx).0,
        "Command center",
        "Three waits in another session"
    );
    home.ask(TWO, "t", confirm());
    home.redraw();
    assert_eq!(
        super::super::tests::entry(&mut home.cx).0,
        "Command center · 1 session needs you"
    );
    act(&home.workspace, &mut home.cx, |ws, window, cx| {
        ws.switch_session("work", window, cx).unwrap();
    });
    home.redraw();
    assert_eq!(
        super::super::tests::entry(&mut home.cx).0,
        "Command center · 1 session needs you"
    );
}
