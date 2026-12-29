//! The VM side: `vmcode FILE` hands a request to the relay, and the relay
//! passes it through its stdin and stdout, an SSH connection, to the desktop.

use std::io::{BufRead, BufReader, Read, Write, stdin, stdout};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use std::{fs, process, thread};

use anyhow::{Context, Result, bail};

use crate::config::xdg_dir;
use crate::request::Request;

/// First line of the relay, sent once it accepts requests.
pub const READY: &str = "ready";
/// Answer of the desktop when VS Code was started.
pub const OK: &str = "ok";

const CLIENT_TIMEOUT: Duration = Duration::from_secs(2);
const DESKTOP_TIMEOUT: Duration = Duration::from_secs(25);
const MAX_REQUEST: u64 = 16 * 1024;

fn socket() -> Result<PathBuf> {
    Ok(xdg_dir("XDG_CACHE_HOME", ".cache")?.join("relay.sock"))
}

/// Ask the desktop to open the path.
pub fn send(request: &Request) -> Result<()> {
    let mut stream = UnixStream::connect(socket()?)
        .context("the desktop is not connected, is its vmcode service running?")?;
    stream.set_read_timeout(Some(DESKTOP_TIMEOUT + CLIENT_TIMEOUT))?;
    writeln!(stream, "{}", request.encode())?;
    let mut answer = String::new();
    stream
        .read_to_string(&mut answer)
        .context("no answer from the desktop")?;
    match answer.trim_end() {
        OK => Ok(()),
        "" => bail!("the connection to the desktop was lost, try again"),
        error => bail!("desktop: {error}"),
    }
}

/// Serve requests until the SSH connection ends.
pub fn serve() -> Result<()> {
    let path = socket()?;
    let directory = path.parent().expect("BUG: socket has a parent");
    fs::create_dir_all(directory)?;
    fs::set_permissions(directory, fs::Permissions::from_mode(0o700))?;
    // Replace the socket of an older relay, whose connection may be dead
    // without it knowing.
    let temporary = path.with_extension(process::id().to_string());
    let listener = UnixListener::bind(&temporary)?;
    fs::rename(&temporary, &path)?;

    let (sender, answers) = channel();
    thread::spawn(move || {
        for line in stdin().lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                break;
            }
        }
        process::exit(0);
    });

    writeln!(stdout(), "{READY}")?;
    for stream in listener.incoming() {
        forward(stream?, &answers)?;
    }
    Ok(())
}

/// Forward one request. Problems of the client are answered to the client;
/// an error means that the desktop is lost.
fn forward(mut stream: UnixStream, answers: &Receiver<String>) -> Result<()> {
    stream.set_read_timeout(Some(CLIENT_TIMEOUT))?;
    let mut line = String::new();
    let read = BufReader::new((&stream).take(MAX_REQUEST)).read_line(&mut line);
    let request = read
        .map_err(Into::into)
        .and_then(|_| Request::decode(line.trim_end_matches('\n')));
    let answer = match request {
        Ok(request) => {
            writeln!(stdout(), "{}", request.encode())?;
            answers
                .recv_timeout(DESKTOP_TIMEOUT)
                .context("no answer from the desktop")?
        }
        Err(error) => format!("{error:#}"),
    };
    // The client may be gone already.
    let _ = writeln!(stream, "{answer}");
    Ok(())
}
