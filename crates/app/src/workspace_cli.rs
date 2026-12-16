//! Terminal-facing workspace commands. The GUI owns all mutations.

use std::path::{Path, PathBuf};
use std::process::{Command as Process, Stdio};
use std::time::{Duration, Instant};

use gentle_core::workspace_commands::{
    self as protocol, Command, Output, Parsed, Reply, SessionInfo, WorkspaceInfo,
};

use crate::{features::workspaces, platform::instance};

#[cfg(windows)]
fn attach_console() {
    // Release builds use the Windows GUI subsystem. Attach only in CLI mode.
    unsafe {
        let _ = windows::Win32::System::Console::AttachConsole(
            windows::Win32::System::Console::ATTACH_PARENT_PROCESS,
        );
    }
}

#[cfg(not(windows))]
fn attach_console() {}

pub fn run(parsed: Result<Parsed, String>) -> i32 {
    attach_console();
    let (command, json) = match parsed {
        Ok(Parsed::Help) => {
            println!("{}", protocol::HELP);
            return 0;
        }
        Ok(Parsed::Run { command, json }) => (command, json),
        Err(error) => {
            eprintln!("Error: {error}");
            return 2;
        }
    };
    let command = match prepare(command) {
        Ok(command) => command,
        Err(error) => {
            eprintln!("Error: {error}");
            return 2;
        }
    };
    match execute(&command).and_then(|output| print_output(output, json)) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("Error: {error}");
            1
        }
    }
}

pub fn run_session(parsed: Result<Parsed, String>) -> i32 {
    attach_console();
    let (command, json) = match parsed {
        Ok(Parsed::Help) => {
            println!("{}", protocol::SESSION_HELP);
            return 0;
        }
        Ok(Parsed::Run { command, json }) => (command, json),
        Err(error) => {
            eprintln!("Error: {error}");
            return 2;
        }
    };
    let command = match prepare_session(command) {
        Ok(command) => command,
        Err(error) => {
            eprintln!("Error: {error}");
            return 2;
        }
    };
    match execute_session(&command).and_then(|output| print_output(output, json)) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("Error: {error}");
            1
        }
    }
}

fn prepare(mut command: Command) -> Result<Command, String> {
    match &mut command {
        Command::OpenTab { root, .. }
        | Command::Create { root, .. }
        | Command::SetRoot { root, .. } => {
            *root = canonical_folder(root)?;
        }
        Command::Remove { force: false, .. } => {
            return Err(
                "Removing a workspace closes its tabs and stops its agents. \
                 Repeat with --force to confirm; files and conversations stay on disk."
                    .into(),
            );
        }
        _ => {}
    }
    Ok(command)
}

fn prepare_session(command: Command) -> Result<Command, String> {
    if let Command::SessionRemove { force: false, .. } = &command {
        return Err(
            "Removing a session closes its workspaces and stops their agents. \
             Repeat with --force to confirm; files and conversations stay on disk."
                .into(),
        );
    }
    Ok(command)
}

fn canonical_folder(path: &Path) -> Result<PathBuf, String> {
    let folder = dunce::canonicalize(path)
        .map_err(|error| format!("Cannot open folder {}: {error}", path.display()))?;
    if !folder.is_dir() {
        return Err(format!("Not a directory: {}", folder.display()));
    }
    Ok(folder)
}

fn execute(command: &Command) -> Reply {
    if let Some(reply) = instance::workspace(command)? {
        return reply;
    }
    // Read-only commands can inspect the last saved state without opening a window.
    if matches!(command, Command::List | Command::Current) {
        let state = workspaces::load();
        let infos = state
            .workspaces
            .iter()
            .enumerate()
            .map(|(index, space)| WorkspaceInfo {
                name: space.name.clone(),
                root: space.root.clone(),
                active: index == state.current,
                tabs: space.tabs.len(),
            })
            .collect();
        return protocol::select(infos, matches!(command, Command::Current));
    }
    start_and_retry(command)
}

fn execute_session(command: &Command) -> Reply {
    if let Some(reply) = instance::workspace(command)? {
        return reply;
    }
    // Read-only session commands can inspect the last saved state too.
    if matches!(command, Command::SessionList | Command::SessionCurrent) {
        let state = workspaces::load();
        return protocol::select_sessions(
            session_infos(&state),
            matches!(command, Command::SessionCurrent),
        );
    }
    start_and_retry(command)
}

fn session_infos(state: &workspaces::SavedState) -> Vec<SessionInfo> {
    state
        .sessions
        .iter()
        .map(|name| SessionInfo {
            name: name.clone(),
            active: name.eq_ignore_ascii_case(&state.current_session),
            workspaces: gentle_core::workspace_sessions::session_indexes(
                state
                    .workspaces
                    .iter()
                    .map(|workspace| Some(workspace.session.as_str())),
                name,
            )
            .len(),
        })
        .collect()
}

fn start_and_retry(command: &Command) -> Reply {
    // No connection was made, so no command was sent. Start the normal app
    // and retry only until a connection exists; never retry an uncertain mutation.
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut child = Process::new(exe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Could not start Gentle Shell Desktop: {e}"))?;
    // The window outlives the command; don't block waiting for it to close.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
        if let Some(reply) = instance::workspace(command)? {
            return reply;
        }
    }
    Err("Gentle Shell Desktop did not start in time; open it and retry.".into())
}

fn print_output(output: Output, json: bool) -> Result<(), String> {
    match output {
        Output::Workspaces(infos) if json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&infos).map_err(|e| e.to_string())?
            );
        }
        Output::Workspaces(infos) => {
            if infos.is_empty() {
                println!("No saved workspaces.");
            } else {
                for info in infos {
                    let marker = if info.active { "*" } else { " " };
                    println!(
                        "{marker} {}\t{}\t{} tab(s)",
                        info.name,
                        info.root.display(),
                        info.tabs
                    );
                }
            }
        }
        Output::Sessions(infos) if json => {
            println!(
                "{}",
                serde_json::to_string_pretty(&infos).map_err(|e| e.to_string())?
            );
        }
        Output::Sessions(infos) => {
            if infos.is_empty() {
                println!("No saved sessions.");
            } else {
                for info in infos {
                    let marker = if info.active { "*" } else { " " };
                    println!("{marker} {}\t{} workspace(s)", info.name, info.workspaces);
                }
            }
        }
        Output::Message(message) => println!("{message}"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gsd_resolves_the_callers_folder_before_sending_the_request() {
        let kind = protocol::TabKind::Agent;
        assert_eq!(
            prepare(Command::OpenTab {
                kind,
                root: ".".into()
            }),
            Ok(Command::OpenTab {
                kind,
                root: dunce::canonicalize(".").unwrap()
            })
        );
    }

    #[test]
    fn gsd_extra_tab_arguments_return_a_usage_error() {
        for word in ["t", "a"] {
            let parsed = protocol::parse_tab(&[word.into(), "foo".into()]);
            assert_eq!(parsed, Err("Usage: gsd t | gsd a".into()));
            assert_eq!(run(parsed), 2);
        }
    }

    #[test]
    fn invalid_folder_is_not_a_fallback() {
        let path = std::env::temp_dir().join(format!("gsd-missing-{}", std::process::id()));
        assert!(
            prepare(Command::Create {
                name: "demo".into(),
                root: path,
            })
            .is_err()
        );
    }

    #[test]
    fn unconfirmed_remove_is_rejected_before_ipc() {
        assert!(
            prepare(Command::Remove {
                name: "demo".into(),
                force: false,
            })
            .is_err()
        );
    }

    #[test]
    fn invalid_session_command_returns_a_usage_error() {
        let parsed = protocol::parse_session(&["bogus".into()]);
        assert_eq!(
            parsed,
            Err("Invalid session command. Run gsd session --help.".into())
        );
        assert_eq!(run_session(parsed), 2);
    }

    #[test]
    fn unconfirmed_session_remove_is_rejected_before_ipc() {
        assert_eq!(
            prepare_session(Command::SessionRemove {
                name: "work".into(),
                force: false,
            }),
            Err(
                "Removing a session closes its workspaces and stops their agents. \
                 Repeat with --force to confirm; files and conversations stay on disk."
                    .into()
            )
        );
        let confirmed = Command::SessionRemove {
            name: "work".into(),
            force: true,
        };
        assert_eq!(prepare_session(confirmed.clone()), Ok(confirmed));
    }

    #[test]
    fn offline_session_list_counts_workspaces_per_session() {
        let state: workspaces::SavedState = serde_json::from_str(
            r#"{
                "sessions": ["default", "work", "personal"],
                "current_session": "work",
                "workspaces": [
                    {"name": "A", "root": "/a", "session": "default"},
                    {"name": "B", "root": "/b", "session": "WORK"},
                    {"name": "C", "root": "/c", "session": "work"},
                    {"name": "D", "root": "/d", "session": "default"}
                ]
            }"#,
        )
        .unwrap();
        assert_eq!(
            session_infos(&state),
            vec![
                SessionInfo {
                    name: "default".into(),
                    active: false,
                    workspaces: 2,
                },
                SessionInfo {
                    name: "work".into(),
                    active: true,
                    workspaces: 2,
                },
                SessionInfo {
                    name: "personal".into(),
                    active: false,
                    workspaces: 0,
                },
            ]
        );
        assert_eq!(
            protocol::select_sessions(session_infos(&state), true),
            Ok(Output::Sessions(vec![SessionInfo {
                name: "work".into(),
                active: true,
                workspaces: 2,
            }]))
        );
    }
}
