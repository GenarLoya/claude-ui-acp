//! The PATH of the user's shell. An app that a desktop starts does not get what
//! the shell's own files add, such as the folders of Node and of the adapter.

use std::{
    env,
    ffi::{OsStr, OsString},
    io::Read as _,
    os::unix::{ffi::OsStringExt as _, process::CommandExt as _},
    path::Path,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

/// A shell that takes longer than this is not waited for.
const TIMEOUT: Duration = Duration::from_secs(5);

/// The PATH to use: that of the user's shell, and then the rest of the app's
/// own. `None` if the shell does not tell.
pub fn shell_path() -> Option<OsString> {
    let shell = env::var_os("SHELL")?;
    let found = ask(Path::new(&shell), TIMEOUT)?;
    Some(join(&found, &env::var_os("PATH").unwrap_or_default()))
}

fn ask(shell: &Path, timeout: Duration) -> Option<OsString> {
    let mut child = Command::new(shell)
        // Some tools add their folders only to interactive shells.
        .args(["-l", "-i", "-c", "/usr/bin/env -0"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        // An interactive shell must not take over the terminal.
        .process_group(0)
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut output = Vec::new();
        if stdout.read_to_end(&mut output).is_ok() {
            // Nobody waits any more after the timeout.
            let _ = sender.send(output);
        }
    });
    let output = receiver.recv_timeout(timeout).ok();
    if output.is_none() {
        // It fails only if the shell has just ended.
        let _ = child.kill();
    }
    let _ = child.wait();
    path_in(&output?)
}

/// The PATH in the output of `env -0`, which can follow a greeting of the shell.
fn path_in(output: &[u8]) -> Option<OsString> {
    output.split(|byte| *byte == 0).find_map(|variable| {
        let line = variable.rsplit(|byte| *byte == b'\n').next()?;
        let path = line.strip_prefix(b"PATH=")?;
        (!path.is_empty()).then(|| OsString::from_vec(path.to_vec()))
    })
}

fn join(first: &OsStr, then: &OsStr) -> OsString {
    let mut folders = Vec::new();
    for folder in env::split_paths(first).chain(env::split_paths(then)) {
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    env::join_paths(folders).unwrap_or_else(|_| then.to_owned())
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt as _, time::Instant};

    use super::*;

    fn shell(folder: &Path, script: &str) -> std::path::PathBuf {
        let path = folder.join("shell");
        fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[test]
    fn reads_the_path_after_a_greeting() {
        let folder = tempfile::tempdir().unwrap();
        let script = r#"echo Welcome; printf 'PATH=/node/bin:/usr/bin\0HOME=/home/me\0'"#;
        let found = ask(&shell(folder.path(), script), TIMEOUT);
        assert_eq!(found, Some("/node/bin:/usr/bin".into()));
        let none = ask(&shell(folder.path(), "echo no"), TIMEOUT);
        assert_eq!(none, None);
        assert_eq!(ask(Path::new("/nowhere/shell"), TIMEOUT), None);
    }

    #[test]
    fn does_not_wait_for_a_shell_that_hangs() {
        let folder = tempfile::tempdir().unwrap();
        let started = Instant::now();
        let slow = shell(folder.path(), "exec sleep 30");
        assert_eq!(ask(&slow, Duration::from_millis(100)), None);
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn keeps_the_folders_of_both_once() {
        let joined = join("/node/bin:/usr/bin".as_ref(), "/usr/bin:/mine".as_ref());
        assert_eq!(joined, "/node/bin:/usr/bin:/mine");
    }
}
