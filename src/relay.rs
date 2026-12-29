//! The VM side: `vmcode FILE` hands a request to the relay, and the relay
//! passes it through its stdin and stdout, an SSH connection, to the desktop.

use std::io::{BufRead, BufReader, Read, Write, stdin, stdout};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use std::{fs, process, thread};

use anyhow::{Context, Result, bail, ensure};

use crate::config::xdg_dir;
use crate::presence::Presence;
use crate::request::Request;

/// First line of the relay, sent once it accepts requests.
pub const READY: &str = "ready";
/// Answer of the desktop when VS Code was started.
pub const OK: &str = "ok";

/// Asks the desktop for its `Presence`; anything else is a `Request`.
pub const PRESENCE: &str = "presence";

const CLIENT_TIMEOUT: Duration = Duration::from_secs(2);
/// A desktop that takes longer to tell its presence is asleep or offline.
const PRESENCE_TIMEOUT: Duration = Duration::from_secs(3);
const DESKTOP_TIMEOUT: Duration = Duration::from_secs(25);
const MAX_REQUEST: u64 = 16 * 1024;

/// A connected desktop.
pub struct Desktop {
    pub name: String,
    pub presence: Presence,
    socket: PathBuf,
}

/// Every desktop has a socket here, named after it.
fn socket_directory() -> Result<PathBuf> {
    Ok(xdg_dir("XDG_CACHE_HOME", ".cache")?.join("desktops"))
}

/// All desktops that answer, the one where the user works first.
pub fn desktops() -> Result<Vec<Desktop>> {
    let Ok(sockets) = fs::read_dir(socket_directory()?) else {
        return Ok(Vec::new());
    };
    let questions: Vec<_> = sockets
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "sock")
        })
        .map(|socket| {
            thread::spawn(move || {
                let answer = ask(&socket, PRESENCE, PRESENCE_TIMEOUT).ok()?;
                Some(Desktop {
                    name: socket.file_stem()?.to_str()?.to_owned(),
                    presence: Presence::decode(&answer).unwrap_or(Presence::UNKNOWN),
                    socket,
                })
            })
        })
        .collect();
    let mut desktops: Vec<_> = questions
        .into_iter()
        .filter_map(|question| question.join().ok().flatten())
        .collect();
    desktops.sort_by(|a, b| (a.presence, &a.name).cmp(&(b.presence, &b.name)));
    Ok(desktops)
}

impl Desktop {
    /// Ask the desktop to open the path.
    pub fn open(&self, request: &Request) -> Result<()> {
        let timeout = DESKTOP_TIMEOUT + CLIENT_TIMEOUT;
        match ask(&self.socket, &request.encode(), timeout)?.as_str() {
            OK => Ok(()),
            error => bail!("{}: {error}", self.name),
        }
    }
}

fn ask(socket: &Path, line: &str, timeout: Duration) -> Result<String> {
    let mut stream = UnixStream::connect(socket)?;
    stream.set_read_timeout(Some(timeout))?;
    writeln!(stream, "{line}")?;
    let mut answer = String::new();
    stream
        .read_to_string(&mut answer)
        .context("no answer from the desktop")?;
    ensure!(!answer.is_empty(), "the connection to the desktop was lost");
    Ok(answer.trim_end().to_owned())
}

/// Serve requests for the named desktop until the SSH connection ends.
pub fn serve(desktop: &str) -> Result<()> {
    let safe = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
    ensure!(
        !desktop.is_empty() && desktop.chars().all(safe),
        "invalid desktop name {desktop:?}"
    );
    let directory = socket_directory()?;
    fs::create_dir_all(&directory)?;
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))?;
    // Replace the socket of an older relay for the same desktop, whose
    // connection may be dead without it knowing.
    let path = directory.join(format!("{desktop}.sock"));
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
    let line = read.map_err(Into::into).and_then(|_| {
        let line = line.trim_end_matches('\n');
        if line == PRESENCE {
            return Ok(line.to_owned());
        }
        Request::decode(line).map(|request| request.encode())
    });
    let answer = match line {
        Ok(line) => {
            writeln!(stdout(), "{line}")?;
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
