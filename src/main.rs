//! Fuzzy-find a git worktree on a remote machine and open it in VS Code.

mod config;
mod presence;
mod relay;
mod remote;
mod request;
mod select;
mod service;
mod tree;

use std::collections::HashSet;
use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode, Stdio};
use std::{env, io::IsTerminal, iter};

use anyhow::{Context, Result, bail};

use config::Config;
use remote::Entry;
use request::Request;

const USAGE: &str = "\
Usage: vmcode [-n] [PROJECT [WORKTREE]]
       vmcode [-n] -t [PROJECT]

Fuzzy-find a git worktree on the remote host and open it in VS Code.
A single match opens directly, several matches open a menu (arrows, Enter).
The original checkout of a project is the worktree called \"main\".

  -n, --print         print the remote path instead of opening VS Code
  -t, --tree          show which branch is stacked on which, pick one to open
                      (with -n only print the tree)
      --completion    print the bash completion script
  -h, --help          show this help

On the VM: vmcode [FILE[:LINE[:COLUMN]] | FOLDER]...
Opens the paths, or the current folder, in VS Code on the desktop where you
work: the unlocked one with the latest input. Every desktop must run the vmcode
service (vmcode --service).

  -l, --desktops      list the connected desktops, the chosen one first

Configuration: ~/.config/vmcode/config.toml (created on the first run)";

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("vmcode: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<ExitCode> {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (mut print, mut tree) = (false, false);
    match args.first().copied() {
        Some("-h" | "--help") => {
            println!("{USAGE}");
            return Ok(ExitCode::SUCCESS);
        }
        Some("--completion") => {
            print!("{}", include_str!("completion.bash"));
            return Ok(ExitCode::SUCCESS);
        }
        Some("--service") => service::run(&Config::load()?),
        // Internal: started on the VM by the service.
        Some("--relay") => {
            config::mark_vm()?;
            relay::serve(args.get(1).copied().unwrap_or("desktop"))?;
            return Ok(ExitCode::SUCCESS);
        }
        _ if config::inside_vm()? => {
            return open_on_desktop(&args);
        }
        // Internal options of the completion script.
        Some("--complete-projects") => {
            print_unique(for_completion()?, |entry| &entry.project);
            return Ok(ExitCode::SUCCESS);
        }
        Some("--complete-worktrees") => {
            let project = args.get(1).copied().unwrap_or_default();
            let entries = select::by_project(for_completion()?, project)?;
            print_unique(entries, |entry| &entry.worktree);
            return Ok(ExitCode::SUCCESS);
        }
        Some("--refresh") => {
            remote::fetch(&Config::load()?)?;
            return Ok(ExitCode::SUCCESS);
        }
        _ => {}
    }
    while let Some(option) = args.first() {
        match *option {
            "-n" | "--print" => print = true,
            "-t" | "--tree" => tree = true,
            _ => break,
        }
        args.remove(0);
    }
    if args.len() > if tree { 1 } else { 2 } || args.iter().any(|arg| arg.starts_with('-')) {
        bail!("invalid arguments\n\n{USAGE}");
    }

    let config = Config::load()?;
    let mut entries = remote::fetch(&config)?;
    if let Some(project) = args.first() {
        entries = select::by_project(entries, project)?;
    }
    if tree {
        // Every repository has exactly one main checkout.
        let all = entries.clone();
        entries.retain(|entry| entry.worktree == "main" && entry.branch != "(folder)");
        let Some(project) = choose(&entries, &config, &args)? else {
            return Ok(ExitCode::from(130));
        };
        return show_tree(&config, &all, &project, print);
    }
    if let Some(worktree) = args.get(1) {
        entries = select::by_worktree(entries, worktree)?;
    }
    let Some(entry) = choose(&entries, &config, &args)? else {
        return Ok(ExitCode::from(130));
    };

    if print {
        println!("{}", entry.path);
        return Ok(ExitCode::SUCCESS);
    }
    open(&config, &entry)
}

/// On the VM: open the paths, or the current folder, on the desktop.
fn open_on_desktop(args: &[&str]) -> Result<ExitCode> {
    if let ["-l" | "--desktops"] = args {
        for desktop in relay::desktops()? {
            println!("{}: {}", desktop.name, desktop.presence);
        }
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(option) = args.iter().find(|arg| arg.starts_with('-')) {
        bail!("option {option} is not available on the VM\n\n{USAGE}");
    }
    let paths = if args.is_empty() { &["."] } else { args };
    let requests: Vec<_> = paths
        .iter()
        .map(|path| Request::from_argument(path))
        .collect::<Result<_>>()?;
    let desktops = relay::desktops()?;
    let desktop = desktops
        .first()
        .context("no desktop is connected, is the vmcode service running there?")?;
    for request in &requests {
        desktop.open(request)?;
    }
    println!("Opened on {}", desktop.name);
    Ok(ExitCode::SUCCESS)
}

/// The only entry, or the one picked in the menu; `None` when cancelled.
fn choose(entries: &[Entry], config: &Config, args: &[&str]) -> Result<Option<Entry>> {
    match entries {
        [] => bail!("nothing on {} matches: {}", config.host, args.join(" ")),
        [entry] => Ok(Some(entry.clone())),
        _ => select::menu(entries, &config.host),
    }
}

fn show_tree(config: &Config, entries: &[Entry], project: &Entry, print: bool) -> Result<ExitCode> {
    let nodes = tree::draw(&remote::branches(config, &project.path)?)?;
    let worktree = |node: &tree::Node| {
        entries
            .iter()
            .find(|entry| entry.project == project.project && entry.branch == node.branch)
    };
    let color = !print || std::io::stdout().is_terminal();
    let paint = |code: &str, text: &str| match color {
        true => format!("\x1b[{code}m{text}\x1b[0m"),
        false => text.to_owned(),
    };
    let lines: Vec<String> = nodes
        .iter()
        .map(|node| {
            let graph = paint("2", &node.graph);
            let note = paint("33", &node.note);
            match worktree(node) {
                Some(entry) => {
                    let name = paint("1;32", &format!("● {}", node.branch));
                    format!("{graph}{name} {note} [{}]", entry.worktree)
                }
                None => format!("{graph}○ {} {note}", node.branch),
            }
        })
        .collect();
    if print {
        println!("{}", lines.join("\n"));
        return Ok(ExitCode::SUCCESS);
    }
    let Some(index) = select::tree_menu(&lines, &project.project)? else {
        return Ok(ExitCode::from(130));
    };
    let node = nodes.get(index).context("BUG: unknown tree line")?;
    match worktree(node) {
        Some(entry) => open(config, entry),
        None => bail!("branch {} has no worktree", node.branch),
    }
}

fn open(config: &Config, entry: &Entry) -> Result<ExitCode> {
    println!("Opening {}:{}", config.host, entry.path);
    let error = Command::new("code")
        .args(["--remote", &format!("ssh-remote+{}", config.host)])
        .arg(&entry.path)
        .exec();
    bail!("cannot run code: {error}")
}

/// Answer at once from the cache and refresh it in the background.
fn for_completion() -> Result<Vec<Entry>> {
    let config = Config::load()?;
    let Some(entries) = remote::cached(&config) else {
        return remote::fetch(&config);
    };
    Command::new(env::current_exe()?)
        .arg("--refresh")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    Ok(entries)
}

fn print_unique(entries: Vec<Entry>, field: fn(&Entry) -> &str) {
    let mut seen = HashSet::new();
    let names = entries.iter().map(field).filter(|name| seen.insert(*name));
    let text: String = names
        .flat_map(|name| iter::once(name).chain(["\n"]))
        .collect();
    print!("{text}");
}
