//! Fuzzy-find a git worktree on a remote machine and open it in VS Code.

mod cli;
mod client;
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

use clap::Parser;
use cli::{DesktopCli, VmCli};
use config::Config;
use remote::Entry;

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
    if config::inside_vm()? {
        let cli = VmCli::parse();
        return match &cli.relay {
            Some(desktop) => serve_desktop(desktop),
            None => client::run(&cli),
        };
    }
    let cli = DesktopCli::parse();
    if let Some(desktop) = &cli.relay {
        // The first connection to a new VM.
        config::mark_vm()?;
        return serve_desktop(desktop);
    }
    if cli.service {
        service::run(&Config::load()?);
    }
    if cli.completion {
        print!("{}", include_str!("completion.bash"));
    } else if cli.complete_projects {
        print_unique(for_completion()?, |entry| &entry.project);
    } else if let Some(project) = &cli.complete_worktrees {
        let entries = select::by_project(for_completion()?, project)?;
        print_unique(entries, |entry| &entry.worktree);
    } else if cli.refresh {
        remote::fetch(&Config::load()?)?;
    } else {
        return find(&cli);
    }
    Ok(ExitCode::SUCCESS)
}

fn serve_desktop(desktop: &str) -> Result<ExitCode> {
    relay::serve(desktop)?;
    Ok(ExitCode::SUCCESS)
}

/// Find a worktree and open it.
fn find(cli: &DesktopCli) -> Result<ExitCode> {
    let config = Config::load()?;
    let mut entries = remote::fetch(&config)?;
    if let Some(project) = &cli.project {
        entries = select::by_project(entries, project)?;
    }
    if cli.tree {
        // Every repository has exactly one main checkout.
        let all = entries.clone();
        entries.retain(|entry| entry.worktree == "main" && entry.branch != "(folder)");
        let Some(project) = choose(&entries, &config, cli)? else {
            return Ok(ExitCode::from(130));
        };
        return show_tree(&config, &all, &project, cli.print);
    }
    if let Some(worktree) = &cli.worktree {
        entries = select::by_worktree(entries, worktree)?;
    }
    let Some(entry) = choose(&entries, &config, cli)? else {
        return Ok(ExitCode::from(130));
    };

    if cli.print {
        println!("{}", entry.path);
        return Ok(ExitCode::SUCCESS);
    }
    open(&config, &entry)
}

/// The only entry, or the one picked in the menu; `None` when cancelled.
fn choose(entries: &[Entry], config: &Config, cli: &DesktopCli) -> Result<Option<Entry>> {
    match entries {
        [] => {
            let words = [cli.project.as_deref(), cli.worktree.as_deref()];
            let words: Vec<_> = words.into_iter().flatten().collect();
            bail!("nothing on {} matches: {}", config.host, words.join(" "))
        }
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
