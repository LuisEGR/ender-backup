//! Runs the ender-backup server (../server), installed next to this program.

use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::{env, io, thread};

use async_channel::Sender;

#[derive(Debug, PartialEq)]
pub enum ServerEvent {
    /// It answers at this address (its own, or that of a server that was already running).
    Ready(String),
    /// It ended without being asked to, and why.
    Stopped(String),
}

/// The server process. Dropping it stops the server.
pub struct Server {
    child: Arc<Mutex<Child>>,
    /// Held open while the app lives: the server exits when it closes, even if we crash.
    stdin: Option<ChildStdin>,
}

impl Server {
    pub fn start(events: Sender<ServerEvent>) -> io::Result<Self> {
        let binary = binary();
        #[cfg(windows)]
        {
            // Earlier versions called it this; upgrading leaves it there.
            let _ = std::fs::remove_file(binary.with_file_name("photo-backup.exe"));
        }
        Self::run(Command::new(binary).args(["serve", "-desktop"]), events)
    }

    fn run(command: &mut Command, events: Sender<ServerEvent>) -> io::Result<Self> {
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn()?;
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().expect("piped");
        let stderr = child.stderr.take().expect("piped");
        let child = Arc::new(Mutex::new(child));

        // Its log comes here too, so only what it says is an error explains why it stopped.
        let last_error = thread::spawn(move || {
            let mut error = None;
            each_line(stderr, |line| {
                if line.starts_with("error:") || line.starts_with("panic:") {
                    error = Some(line.to_string());
                }
            });
            error
        });
        let watched = child.clone();
        thread::spawn(move || {
            let mut ready = false;
            each_line(stdout, |line| {
                if let Some(url) = line.strip_prefix("ENDER_BACKUP_URL=") {
                    ready = true;
                    let _ = events.send_blocking(ServerEvent::Ready(url.to_string()));
                }
            });
            let last_error = last_error.join().unwrap_or_default();
            // Its output is closed, so it's ending: this doesn't hold the lock for long.
            let Ok(status) = watched.lock().unwrap().wait() else { return };
            // Ending well after giving an address: another server was already running.
            if !ready || !status.success() {
                let why = last_error.unwrap_or_else(|| status.to_string());
                let _ = events.send_blocking(ServerEvent::Stopped(why));
            }
        });
        Ok(Server { child, stdin })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // Closing its input lets it withdraw its Bonjour announcement before it exits.
        drop(self.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            match self.child.try_lock().map(|mut c| c.try_wait()) {
                Ok(Ok(None)) => thread::sleep(Duration::from_millis(20)),
                // Ended, or the thread above is already waiting for its end.
                _ => return,
            }
        }
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
        }
    }
}

fn each_line(output: impl Read, mut f: impl FnMut(&str)) {
    let mut output = BufReader::new(output);
    let mut line = Vec::new();
    // Bytes, not lines(): a path that isn't UTF-8 mustn't end the reading.
    while output.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
        f(String::from_utf8_lossy(&line).trim());
        line.clear();
    }
}

fn binary() -> PathBuf {
    let name = if cfg!(windows) { "ender-backup.exe" } else { "ender-backup" };
    let beside = env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join(name)));
    match beside {
        Some(path) if path.exists() => path,
        // `cargo run`: where build.rs puts it.
        _ if cfg!(debug_assertions) => env!("SERVER_BINARY").into(),
        Some(path) => path,
        None => name.into(),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn run(script: &str) -> (Server, async_channel::Receiver<ServerEvent>) {
        let (tx, rx) = async_channel::unbounded();
        (Server::run(Command::new("sh").args(["-c", script]), tx).unwrap(), rx)
    }

    #[test]
    fn says_where_it_answers_and_stops_with_us() {
        let (server, rx) = run("echo hello; echo ENDER_BACKUP_URL=http://localhost:1/; cat");
        assert_eq!(rx.recv_blocking().unwrap(), ServerEvent::Ready("http://localhost:1/".into()));
        let child = server.child.clone();
        let started = Instant::now();
        drop(server);
        assert!(child.lock().unwrap().wait().unwrap().success(), "it ended by itself");
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(rx.recv_blocking().is_err(), "stopping it isn't an error");
    }

    #[test]
    fn explains_why_it_stopped() {
        let (_server, rx) = run("echo 'error: port taken' >&2; echo bye >&2; exit 1");
        assert_eq!(rx.recv_blocking().unwrap(), ServerEvent::Stopped("error: port taken".into()));
        let (_server, rx) = run("echo 'Received IMG_1.HEIC' >&2; exit 3");
        let ServerEvent::Stopped(why) = rx.recv_blocking().unwrap() else { panic!() };
        assert!(why.contains('3'), "{why}");
    }

    #[test]
    fn another_one_already_running() {
        let (_server, rx) = run("echo ENDER_BACKUP_URL=http://localhost:1/");
        assert_eq!(rx.recv_blocking().unwrap(), ServerEvent::Ready("http://localhost:1/".into()));
        assert!(rx.recv_blocking().is_err());
    }
}
