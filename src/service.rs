//! The desktop side: keep a relay running on the VM and open what it asks for.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

use anyhow::{Context, Result, ensure};

use crate::config::Config;
use crate::presence::Presence;
use crate::relay::{OK, PRESENCE, READY};
use crate::request::Request;

const MIN_DELAY: Duration = Duration::from_secs(2);
const MAX_DELAY: Duration = Duration::from_secs(60);

/// Stay connected to the VM forever.
pub fn run(config: &Config) -> ! {
    let mut delay = MIN_DELAY;
    loop {
        let mut connected = false;
        if let Err(error) = connection(config, &mut connected) {
            eprintln!("{error:#}");
        }
        delay = if connected {
            MIN_DELAY
        } else {
            MAX_DELAY.min(delay * 2)
        };
        eprintln!("disconnected, next attempt in {} s", delay.as_secs());
        sleep(delay);
    }
}

fn connection(config: &Config, connected: &mut bool) -> Result<()> {
    let mut ssh = Command::new("ssh")
        .args(["-T", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10"])
        .args([
            "-o",
            "ServerAliveInterval=15",
            "-o",
            "ServerAliveCountMax=3",
        ])
        .arg(&config.host)
        .arg(format!(
            "exec ~/.local/bin/vmcode --relay {}",
            desktop_name()?
        ))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("cannot run ssh")?;
    let mut answers = ssh.stdin.take().expect("BUG: stdin is piped");
    let requests = BufReader::new(ssh.stdout.take().expect("BUG: stdout is piped"));
    let result = serve(config, requests, &mut answers, connected);
    // Closing its stdin ends the relay, and so ssh.
    drop(answers);
    let _ = ssh.kill();
    ssh.wait()?;
    result
}

fn serve(
    config: &Config,
    requests: impl BufRead,
    answers: &mut impl Write,
    connected: &mut bool,
) -> Result<()> {
    for line in requests.lines() {
        let line = line?;
        if !*connected {
            ensure!(line == READY, "unexpected output of the relay: {line:?}");
            *connected = true;
            eprintln!("connected to {}", config.host);
            continue;
        }
        if line == PRESENCE {
            writeln!(answers, "{}", Presence::local().encode())?;
            continue;
        }
        let answer = match Request::decode(&line).and_then(|request| open(config, &request)) {
            Ok(()) => OK.to_owned(),
            Err(error) => format!("{error:#}").replace('\n', " "),
        };
        eprintln!("{line:?}: {answer}");
        writeln!(answers, "{answer}")?;
    }
    Ok(())
}

/// Host name of this machine, safe for a shell and a file name.
fn desktop_name() -> Result<String> {
    let name = fs::read_to_string("/proc/sys/kernel/hostname")?;
    let safe = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
    Ok(name.trim().chars().map(safe).collect())
}

fn open(config: &Config, request: &Request) -> Result<()> {
    // A scope of its own keeps VS Code running when this service stops.
    let status = Command::new("systemd-run")
        .args(["--user", "--scope", "--quiet", "--collect", "code"])
        .args(request.code_arguments(&config.host))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()
        .context("cannot run systemd-run")?;
    ensure!(status.success(), "code failed: {status}");
    Ok(())
}
