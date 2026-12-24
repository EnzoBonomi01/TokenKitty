//! Finds, starts and stops the official CLIs of the providers.
use std::path::Path;
use std::process::{Child, Command};

#[cfg(unix)]
pub use unix::{dirs, find, remove_dir};

/// A CLI that runs in the background. Stop it with [`stop`].
pub fn command(exe: &Path) -> Command {
    let mut command = Command::new(exe);
    command.current_dir(std::env::temp_dir());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // npm installs a CLI as a `#!/usr/bin/env node` script. It needs `node` on PATH and
        // starts the real program as a child, so the whole group has to stop together.
        command.process_group(0);
        let own_dir = exe.parent().map(Path::to_path_buf);
        if let Ok(path) = std::env::join_paths(own_dir.into_iter().chain(dirs())) {
            command.env("PATH", path);
        }
    }
    command
}

/// Ends a CLI started with [`command`] that nobody waited for yet.
pub fn stop(child: &mut Child) {
    #[cfg(unix)]
    unsafe {
        // The child is still unreaped, so its id cannot name another group.
        libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(unix)]
mod unix {
    use crate::collectors::user_home_dir;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    /// Where a CLI may be, best place first. An app opened from Finder gets a PATH with none of
    /// the folders people install tools in, so the usual ones are listed here.
    pub fn dirs() -> Vec<PathBuf> {
        let mut dirs = user_home_dir().map_or_else(Vec::new, |home| home_dirs(&home));
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
        dirs.extend(
            std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                .filter(|d| d.is_absolute()),
        );
        dirs
    }

    /// Removes the folder of a CLI that was just stopped. Its processes take a moment to end, and
    /// a file they still write in the middle of this would keep the folder there.
    pub fn remove_dir(dir: &Path) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while std::fs::remove_dir_all(dir).is_err() && dir.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    pub fn find(name: &str) -> Option<PathBuf> {
        dirs()
            .into_iter()
            .map(|d| d.join(name))
            .find(|p| p.is_file())
    }

    fn home_dirs(home: &Path) -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = [
            ".local/bin",
            ".claude/local",
            ".npm-global/bin",
            ".volta/bin",
            ".bun/bin",
            ".local/share/mise/shims",
            ".asdf/shims",
        ]
        .into_iter()
        .map(|dir| home.join(dir))
        .collect();
        // nvm keeps one folder per Node version. The newest one comes first.
        let mut versions: Vec<(Vec<u32>, PathBuf)> =
            std::fs::read_dir(home.join(".nvm/versions/node"))
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let version = name
                        .trim_start_matches('v')
                        .split('.')
                        .map(|n| n.parse().unwrap_or(0))
                        .collect();
                    (version, entry.path().join("bin"))
                })
                .collect();
        versions.sort_by(|a, b| b.0.cmp(&a.0));
        dirs.extend(versions.into_iter().map(|(_, dir)| dir));
        dirs
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn newest_node_version_comes_first() {
            let home = std::env::temp_dir().join(format!("tokenkitty-dirs-{}", std::process::id()));
            let nvm = home.join(".nvm/versions/node");
            for version in ["v9.11.2", "v22.3.0", "v22.12.0"] {
                std::fs::create_dir_all(nvm.join(version).join("bin")).unwrap();
            }
            let dirs = home_dirs(&home);
            assert_eq!(dirs[0], home.join(".local/bin"));
            assert_eq!(
                dirs[dirs.len() - 3..],
                ["v22.12.0", "v22.3.0", "v9.11.2"].map(|v| nvm.join(v).join("bin"))
            );
            std::fs::remove_dir_all(home).unwrap();
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read};
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    #[test]
    fn stopping_a_cli_also_stops_the_program_it_started() {
        // Like npm's shims: a script that waits for the real program, which shares its stdout.
        let mut child = command(Path::new("/bin/sh"))
            .args(["-c", "sleep 30 & echo ready; wait"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut text = String::new();
        out.read_line(&mut text).unwrap();

        let stopping = Instant::now();
        stop(&mut child);
        // The pipe only ends once no process holds it.
        out.read_to_string(&mut text).unwrap();
        assert!(stopping.elapsed() < Duration::from_secs(20));
    }

    #[test]
    fn a_folder_goes_away_even_while_a_cli_still_writes_to_it() {
        let dir = std::env::temp_dir().join(format!("tokenkitty-remove-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let writing = dir.clone();
        let cli = std::thread::spawn(move || {
            let started = Instant::now();
            while started.elapsed() < Duration::from_millis(200) {
                let _ = std::fs::write(writing.join("status"), "0");
            }
        });
        remove_dir(&dir);
        cli.join().unwrap();
        assert!(!dir.exists());
    }
}
