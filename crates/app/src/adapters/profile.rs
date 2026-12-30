//! The folder of a Claude account, as Orca makes it: it shares everything of
//! `~/.claude` (skills, agents, commands, plugins, settings, history…) through
//! links, and keeps only its own login and the caches of its organization.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// What belongs to one account and is never shared.
fn is_own(name: &str) -> bool {
    const OWN: [&str; 10] = [
        ".credentials.json",
        ".claude.json",
        ".last-cleanup",
        "backups",
        "cache",
        "sessions",
        "state",
        "statsig",
        "telemetry",
        "daemon",
    ];
    OWN.contains(&name)
        || ["policy-limits", "remote-settings", "daemon"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
}

/// Where the shared configuration is: `~/.claude`.
pub fn shared(home: &Path) -> PathBuf {
    home.join(".claude")
}

/// Makes `profile` share what `shared` has, linking each entry that it lacks.
/// It never replaces what is there, so it is safe to run again, also on a
/// folder that Orca made. Without a login of its own, Claude Code asks for one.
pub fn prepare(profile: &Path, shared: &Path) -> io::Result<()> {
    fs::create_dir_all(profile)?;
    let Ok(entries) = fs::read_dir(shared) else {
        return Ok(());
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let target = profile.join(&name);
        if is_own(&name.to_string_lossy()) || fs::symlink_metadata(&target).is_ok() {
            continue;
        }
        let source = entry.path();
        if entry.file_type()?.is_dir() || source.is_dir() {
            link_dir(&source, &target)?;
        } else {
            link_file(&source, &target)?;
        }
    }
    Ok(())
}

#[cfg(windows)]
fn link_dir(source: &Path, target: &Path) -> io::Result<()> {
    // A junction needs no privilege, unlike a directory symlink. `mklink`
    // takes only backslashes.
    let native = |path: &Path| path.components().collect::<PathBuf>();
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let status = std::process::Command::new("cmd")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["/C", "mklink", "/J"])
        .arg(native(target))
        .arg(native(source))
        .stdout(std::process::Stdio::null())
        .status()?;
    match status.success() {
        true => Ok(()),
        false => Err(io::Error::other(format!(
            "Cannot link {} to {}",
            target.display(),
            source.display()
        ))),
    }
}

#[cfg(unix)]
fn link_dir(source: &Path, target: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(source, target)
}

/// A symlink where the system allows one, else a hard link, else a copy.
fn link_file(source: &Path, target: &Path) -> io::Result<()> {
    #[cfg(windows)]
    let linked = std::os::windows::fs::symlink_file(source, target);
    #[cfg(unix)]
    let linked = std::os::unix::fs::symlink(source, target);
    linked
        .or_else(|_| fs::hard_link(source, target))
        .or_else(|_| fs::copy(source, target).map(drop))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_all_but_the_login() {
        let root = tempfile::tempdir().unwrap();
        let shared = root.path().join("shared");
        fs::create_dir_all(shared.join("skills/mine")).unwrap();
        fs::write(shared.join("skills/mine/SKILL.md"), "skill").unwrap();
        fs::write(shared.join("settings.json"), "{}").unwrap();
        fs::write(shared.join(".credentials.json"), "personal").unwrap();
        fs::create_dir_all(shared.join("sessions")).unwrap();

        let profile = root.path().join("accounts/work");
        prepare(&profile, &shared).unwrap();
        let read = |path: &str| fs::read_to_string(profile.join(path)).unwrap();
        assert_eq!(read("skills/mine/SKILL.md"), "skill");
        assert_eq!(read("settings.json"), "{}");
        assert!(!profile.join(".credentials.json").exists(), "its own login");
        assert!(!profile.join("sessions").exists());

        // A skill added later shows through the link; its login stays.
        fs::write(shared.join("skills/mine/new.md"), "new").unwrap();
        fs::write(profile.join(".credentials.json"), "work").unwrap();
        fs::create_dir_all(shared.join("rules")).unwrap();
        prepare(&profile, &shared).unwrap();
        assert_eq!(read("skills/mine/new.md"), "new");
        assert_eq!(read(".credentials.json"), "work");
        assert!(
            profile.join("rules").is_dir(),
            "new entries link on the next run"
        );
        assert_eq!(
            fs::read_to_string(shared.join(".credentials.json")).unwrap(),
            "personal"
        );
    }
}
