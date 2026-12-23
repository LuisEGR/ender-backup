//! One Ender at a time: a second launch asks the first to show its window, and ends.

use std::io::{Read, Write};
use std::{io, thread};

use interprocess::local_socket::{ListenerOptions, Name, Stream, prelude::*};

#[cfg(windows)]
fn name() -> io::Result<Name<'static>> {
    use interprocess::local_socket::GenericNamespaced;
    // Pipes are shared by everyone on the computer; each user has their own Ender.
    let user = std::env::var("USERNAME").unwrap_or_default();
    format!("xyz.luisg.ender-{user}").to_ns_name::<GenericNamespaced>()
}

#[cfg(unix)]
fn path() -> std::path::PathBuf {
    crate::paths::beside_server_config("desktop.sock")
}

#[cfg(unix)]
fn name() -> io::Result<Name<'static>> {
    path().to_fs_name::<interprocess::local_socket::GenericFilePath>()
}

/// Asks the Ender that's already running, if there is one, to show its window (or, with
/// `show` false, just finds out). True: it's running and this one should end.
pub fn already_running(show: bool) -> bool {
    let Ok(mut stream) = name().and_then(Stream::connect) else { return false };
    #[cfg(windows)]
    unsafe {
        // The click that launched us gives us the right to come to the front: pass it on.
        use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
        AllowSetForegroundWindow(ASFW_ANY);
    }
    let _ = stream.write_all(&[show as u8]);
    true
}

/// Calls `on_show` each time another launch asks for the window.
pub fn listen(on_show: impl Fn() + Send + 'static) -> io::Result<()> {
    #[cfg(unix)]
    {
        // Nobody answered on it: it's left over from an Ender that didn't end well.
        let _ = std::fs::remove_file(path());
        if let Some(dir) = path().parent() {
            std::fs::create_dir_all(dir)?;
        }
    }
    let listener = ListenerOptions::new().name(name()?).create_sync()?;
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut show = [0];
            if stream.read_exact(&mut show).is_ok() && show == [1] {
                on_show();
            }
        }
    });
    Ok(())
}
