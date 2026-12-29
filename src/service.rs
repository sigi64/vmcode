//! The desktop side: keep a relay running on the VM and open what it asks for.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::Duration;

use anyhow::{Context, Result, ensure};

use crate::config::Config;
use crate::relay::{OK, READY};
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
        .args([&config.host, "exec ~/.local/bin/vmcode --relay"])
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
        let answer = match Request::decode(&line).and_then(|request| open(config, &request)) {
            Ok(()) => OK.to_owned(),
            Err(error) => format!("{error:#}").replace('\n', " "),
        };
        eprintln!("{line:?}: {answer}");
        writeln!(answers, "{answer}")?;
    }
    Ok(())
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
