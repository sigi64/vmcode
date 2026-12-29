//! The `vmcode FILE` command on the VM.

use std::io::{IsTerminal, stdin, stdout};
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{Context, Result, bail};

use crate::presence::Presence;
use crate::relay::{self, Desktop};
use crate::request::Request;
use crate::{USAGE, select};

/// Somebody who typed a command uses a desktop with a shorter idle time.
const AT_WORK: Duration = Duration::from_secs(5 * 60);
/// Another desktop used this recently may be the right one, too.
const JUST_USED: Duration = Duration::from_secs(30);

pub fn run(args: &[&str]) -> Result<ExitCode> {
    let (mut ask, mut name) = (false, None);
    let mut paths = args;
    while let [option, rest @ ..] = paths
        && option.starts_with('-')
    {
        paths = rest;
        match *option {
            "-l" | "--desktops" => {
                for desktop in relay::desktops()? {
                    println!("{}: {}", desktop.name, desktop.presence);
                }
                return Ok(ExitCode::SUCCESS);
            }
            "-a" | "--ask" => ask = true,
            "-o" | "--on" => {
                let (value, rest) = paths.split_first().context("--on needs a desktop")?;
                name = Some(*value);
                paths = rest;
            }
            "--" => break,
            _ => bail!("option {option} is not available on the VM\n\n{USAGE}"),
        }
    }
    let paths = if paths.is_empty() { &["."] } else { paths };
    let requests: Vec<_> = paths
        .iter()
        .map(|path| Request::from_argument(path))
        .collect::<Result<_>>()?;

    let desktops = relay::desktops()?;
    let first = desktops
        .first()
        .context("no desktop is connected, is the vmcode service running there?")?;
    let presences: Vec<_> = desktops.iter().map(|desktop| desktop.presence).collect();
    // Agents and scripts have no terminal and nobody to answer the menu.
    let interactive = stdin().is_terminal() && stdout().is_terminal();
    let desktop = if let Some(name) = name {
        by_name(&desktops, name)?
    } else if ask || (interactive && is_unclear(&presences)) {
        match menu(&desktops)? {
            Some(desktop) => desktop,
            None => return Ok(ExitCode::from(130)),
        }
    } else {
        first
    };
    for request in &requests {
        desktop.open(request)?;
    }
    println!("Opened on {}", desktop.name);
    Ok(ExitCode::SUCCESS)
}

/// Whether the user may work elsewhere than on the first desktop.
fn is_unclear(presences: &[Presence]) -> bool {
    let used_within = |presence: &Presence, limit| {
        !presence.locked && presence.idle.is_some_and(|idle| idle < limit)
    };
    match presences {
        [] | [_] => false,
        [first, second, ..] => !used_within(first, AT_WORK) || used_within(second, JUST_USED),
    }
}

/// The desktop with the name, or the only one whose name contains it.
fn by_name<'a>(desktops: &'a [Desktop], name: &str) -> Result<&'a Desktop> {
    let exact = desktops.iter().find(|desktop| desktop.name == name);
    let similar: Vec<_> = desktops
        .iter()
        .filter(|desktop| desktop.name.contains(name))
        .collect();
    match (exact, similar.as_slice()) {
        (Some(desktop), _) => Ok(desktop),
        (None, [desktop]) => Ok(*desktop),
        _ => {
            let names: Vec<_> = desktops.iter().map(|d| d.name.as_str()).collect();
            bail!(
                "no single desktop {name:?}, connected: {}",
                names.join(", ")
            )
        }
    }
}

fn menu(desktops: &[Desktop]) -> Result<Option<&Desktop>> {
    let lines = desktops
        .iter()
        .map(|desktop| format!("{}  {}", desktop.name, desktop.presence));
    let picked = select::fzf(
        lines,
        &[
            "--height=~50%",
            "--layout=reverse",
            "--border",
            "--prompt=open on> ",
            "--header=↑/↓ select, Enter open, Esc cancel",
        ],
    )?;
    Ok(picked.first().and_then(|&index| desktops.get(index)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_only_when_unclear() {
        let used = |seconds| Presence {
            locked: false,
            idle: Some(Duration::from_secs(seconds)),
        };
        let locked = Presence {
            locked: true,
            ..used(1)
        };
        assert!(!is_unclear(&[used(9999)]));
        assert!(!is_unclear(&[used(1), used(6000)]));
        assert!(!is_unclear(&[used(1), locked]));
        assert!(is_unclear(&[used(1), used(10)]));
        assert!(is_unclear(&[used(3000), used(6000)]));
        assert!(is_unclear(&[locked, locked]));
        assert!(is_unclear(&[Presence::UNKNOWN, Presence::UNKNOWN]));
    }
}
