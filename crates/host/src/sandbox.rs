//! The box an extension runs in: the system's programs to read, its own folder, one folder to write, and nothing else.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Looked up here and not in `PATH`, which anybody could have changed.
pub fn program() -> Option<PathBuf> {
    Some(PathBuf::from("/usr/bin/bwrap")).filter(|p| p.is_file())
}

/// The arguments for `bwrap` to run `run`, a file in `folder`. `keeps` is the folder it may write to.
pub fn arguments(root: &Path, folder: &Path, keeps: &Path, run: &str, language: Option<OsString>) -> Vec<OsString> {
    let mut args: Vec<OsString> = Vec::new();
    let mut add = |words: &[&dyn AsRef<std::ffi::OsStr>]| args.extend(words.iter().map(|w| w.as_ref().to_owned()));
    // no network, no other processes, no shared memory, no terminal to write into, and none of this outlives the host
    add(&[&"--unshare-all", &"--die-with-parent", &"--new-session", &"--cap-drop", &"ALL", &"--clearenv"]);
    add(&[&"--ro-bind", &root.join("usr"), &"/usr"]);
    // links into /usr on Arch, folders elsewhere
    for name in ["bin", "sbin", "lib", "lib64"] {
        let (here, there) = (root.join(name), Path::new("/").join(name));
        if let Ok(target) = std::fs::read_link(&here) {
            add(&[&"--symlink", &target, &there]);
        } else if here.is_dir() {
            add(&[&"--ro-bind", &here, &there]);
        }
    }
    // where to find libraries; and on Debian some programs in /usr are links to here
    for name in ["etc/ld.so.cache", "etc/alternatives"] {
        add(&[&"--ro-bind-try", &root.join(name), &Path::new("/").join(name)]);
    }
    add(&[&"--proc", &"/proc", &"--dev", &"/dev", &"--tmpfs", &"/tmp"]);
    add(&[&"--ro-bind", &folder, &"/app", &"--bind", &keeps, &"/data", &"--chdir", &"/data"]);
    add(&[&"--setenv", &"PATH", &"/usr/bin", &"--setenv", &"HOME", &"/data"]);
    if let Some(language) = language {
        add(&[&"--setenv", &"LANG", &language]);
    }
    add(&[&"--", &Path::new("/app").join(run)]);
    args
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    /// Runs a script in the real sandbox and gives what it printed.
    fn inside(script: &str) -> String {
        static NUMBER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NUMBER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let here = std::env::temp_dir().join(format!("zohara-sandbox-{}-{n}", std::process::id()));
        let (app, keeps) = (here.join("app"), here.join("keeps"));
        std::fs::create_dir_all(&app).unwrap();
        std::fs::create_dir_all(&keeps).unwrap();
        let file = app.join("run");
        std::fs::File::create(&file).unwrap().write_all(format!("#!/bin/sh\n{script}\n").as_bytes()).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut command = Command::new(program().expect("bubblewrap has to be installed"));
        command.args(arguments(Path::new("/"), &app, &keeps, "run", None)).env("SECRET", "from-outside");
        let out = command.output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        std::fs::remove_dir_all(&here).unwrap();
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    #[test]
    fn it_sees_nothing_of_the_person() {
        assert_eq!(inside("ls /"), "app\nbin\ndata\ndev\netc\nlib\nlib64\nproc\nsbin\ntmp\nusr");
        assert_eq!(inside("ls /home /root /run /var 2>/dev/null | wc -l"), "0");
        assert_eq!(inside("ls /etc | grep -v alternatives"), "ld.so.cache");
        assert_eq!(inside("echo \"$SECRET$WAYLAND_DISPLAY$XDG_RUNTIME_DIR$DBUS_SESSION_BUS_ADDRESS\""), "");
    }

    #[test]
    fn it_has_no_network_and_sees_no_other_process() {
        assert_eq!(inside("tail -n +3 /proc/net/dev | cut -d: -f1 | tr -d ' '"), "lo");
        assert_eq!(inside("ls /proc | grep -c '^[0-9]' | { read n; [ \"$n\" -le 6 ] && echo few; }"), "few");
    }

    #[test]
    fn it_writes_only_to_its_own_folder() {
        assert_eq!(inside("echo x > /data/kept && cat /data/kept"), "x");
        assert_eq!(inside("(echo x > /app/run) 2>/dev/null || echo no"), "no");
        assert_eq!(inside("(echo x > /usr/x) 2>/dev/null || echo no"), "no");
    }
}
