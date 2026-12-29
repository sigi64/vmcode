use std::collections::HashSet;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::{fs, process};

use anyhow::{Context, Result, ensure};

use crate::config::{Config, xdg_dir};

const LIST_SCRIPT: &str = include_str!("list.sh");
const BRANCHES_SCRIPT: &str = include_str!("branches.sh");

/// One folder that can be opened.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub project: String,
    pub worktree: String,
    pub branch: String,
    pub path: String,
}

/// List all entries on the host, most recently used first, and cache them.
pub fn fetch(config: &Config) -> Result<Vec<Entry>> {
    let listing = run(config, &script(config)).context("cannot list worktrees")?;
    let entries = parse(&listing);
    ensure!(!entries.is_empty(), "no projects found on {}", config.host);

    let cache = cache_path(config)?;
    let temporary = cache.with_extension(process::id().to_string());
    fs::create_dir_all(cache.parent().expect("BUG: cache has a parent"))?;
    fs::write(&temporary, listing.as_bytes())?;
    fs::rename(&temporary, &cache)?;
    Ok(entries)
}

/// List the branches of a repository for `tree::draw`.
pub fn branches(config: &Config, repository: &str) -> Result<String> {
    let hidden: Vec<_> = config.hidden_branches.iter().map(|p| quote(p)).collect();
    let script = format!(
        "REPO={}\nHIDDEN=({})\n{BRANCHES_SCRIPT}",
        quote(repository),
        hidden.join(" ")
    );
    run(config, &script).context("cannot list branches")
}

/// Run a bash script on the host and return its output.
fn run(config: &Config, script: &str) -> Result<String> {
    let mut child = Command::new("ssh")
        .args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=10"])
        .args([config.host.as_str(), "bash", "-s"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("cannot run ssh")?;
    // A failed write means ssh ended early; its exit status tells why.
    let _ = child
        .stdin
        .take()
        .expect("BUG: stdin is piped")
        .write_all(script.as_bytes());
    let output = child.wait_with_output()?;
    ensure!(
        output.status.success(),
        "ssh {} failed: {}",
        config.host,
        output.status
    );

    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Entries of the last `fetch`, if there are any.
pub fn cached(config: &Config) -> Option<Vec<Entry>> {
    let listing = fs::read_to_string(cache_path(config).ok()?).ok()?;
    Some(parse(&listing)).filter(|entries| !entries.is_empty())
}

fn cache_path(config: &Config) -> Result<PathBuf> {
    let name = config.host.replace('/', "_");
    Ok(xdg_dir("XDG_CACHE_HOME", ".cache")?.join(format!("{name}.list")))
}

fn parse(listing: &str) -> Vec<Entry> {
    let mut rows: Vec<(u64, Entry)> = listing
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t').map(str::to_owned);
            let used = fields.next()?.parse().ok()?;
            let entry = Entry {
                project: fields.next()?,
                worktree: fields.next()?,
                branch: fields.next()?,
                path: fields.next()?,
            };
            Some((used, entry))
        })
        .collect();
    // Git entries come before plain folders, so a repository listed as both
    // keeps its branch.
    let mut seen = HashSet::new();
    rows.retain(|(_, entry)| seen.insert(entry.path.clone()));
    rows.sort_by_key(|(used, _)| std::cmp::Reverse(*used));
    rows.into_iter().map(|(_, entry)| entry).collect()
}

fn script(config: &Config) -> String {
    let array = |values: &[String], quote: fn(&str) -> String| {
        let quoted: Vec<_> = values.iter().map(|value| quote(value)).collect();
        quoted.join(" ")
    };
    format!(
        "ROOTS=({})\nFOLDERS=({})\nEXCLUDE=({})\nDEPTH={}\n{LIST_SCRIPT}",
        array(&config.roots, quote_path),
        array(&config.folders, quote_path),
        array(&config.exclude, quote),
        config.max_depth,
    )
}

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Quote a path, leaving a leading `~` to the remote home.
fn quote_path(path: &str) -> String {
    match path.strip_prefix('~') {
        Some(rest) => format!("\"$HOME\"{}", quote(rest)),
        None => quote(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_for_the_remote_shell() {
        assert_eq!(quote_path("~/a b"), "\"$HOME\"'/a b'");
        assert_eq!(quote_path("/x'; rm y"), r"'/x'\''; rm y'");
    }

    #[test]
    fn parses_newest_first_without_duplicates() {
        let entries =
            parse("1\ta\tmain\tmaster\t/a\n5\tb\tmain\tdev\t/b\n9\ta\tmain\t(folder)\t/a\nbad\n");
        let found: Vec<_> = entries.iter().map(|e| (&*e.path, &*e.branch)).collect();
        assert_eq!(found, [("/b", "dev"), ("/a", "master")]);
    }
}
