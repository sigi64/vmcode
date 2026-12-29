use std::io::Write;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

use crate::remote::Entry;

/// Entries whose project matches: exactly (also by its last path part), as a
/// substring, or fuzzily, whichever comes first.
pub fn by_project(entries: Vec<Entry>, query: &str) -> Result<Vec<Entry>> {
    filter(entries, query, |entry| {
        let base = entry.project.rsplit('/').next().unwrap_or_default();
        vec![&entry.project, base]
    })
}

/// Entries whose worktree or branch matches: exactly, as a
/// substring, or fuzzily, whichever comes first.
pub fn by_worktree(entries: Vec<Entry>, query: &str) -> Result<Vec<Entry>> {
    filter(entries, query, |entry| vec![&entry.worktree, &entry.branch])
}

fn filter(entries: Vec<Entry>, query: &str, names: fn(&Entry) -> Vec<&str>) -> Result<Vec<Entry>> {
    // Fuzzy matching finds scattered letters, so it is only the last resort.
    let lower = query.to_lowercase();
    let exact = |name: &str| name == query;
    let contains = |name: &str| name.to_lowercase().contains(&lower);
    let tiers: [&dyn Fn(&str) -> bool; 2] = [&exact, &contains];
    for matches in tiers {
        let found: Vec<_> = entries
            .iter()
            .filter(|entry| names(entry).into_iter().any(matches))
            .cloned()
            .collect();
        if !found.is_empty() {
            return Ok(found);
        }
    }
    let lines = entries.iter().map(|entry| names(entry).join(" "));
    let picked = fzf(lines, &["--filter", query])?;
    Ok(pick(&entries, &picked))
}

/// Let the user pick one entry with the arrow keys; `None` when cancelled.
pub fn menu(entries: &[Entry], host: &str) -> Result<Option<Entry>> {
    let width = |field: fn(&Entry) -> &str| {
        let lengths = entries.iter().map(|entry| field(entry).chars().count());
        lengths.max().unwrap_or(0)
    };
    let project = width(|entry| &entry.project);
    let worktree = width(|entry| &entry.worktree);
    let lines = entries.iter().map(|entry| {
        format!(
            "{:project$}  {:worktree$}  {}",
            entry.project, entry.worktree, entry.branch
        )
    });
    let prompt = format!("--prompt={host}> ");
    let picked = fzf(
        lines,
        &[
            "--height=60%",
            "--layout=reverse",
            "--border",
            "--header=↑/↓ select, Enter open, Esc cancel",
            &prompt,
        ],
    )?;
    Ok(pick(entries, &picked).pop())
}

/// Let the user pick a line of a drawn tree; `None` when cancelled.
pub fn tree_menu(lines: &[String], project: &str) -> Result<Option<usize>> {
    let prompt = format!("--prompt={project}> ");
    let picked = fzf(
        lines.iter().cloned(),
        &[
            "--ansi",
            // Keep the tree order; unsorted fuzzy matches would hide the best one.
            "--no-sort",
            "--exact",
            "--height=~90%",
            "--layout=reverse",
            "--border",
            "--header=● has a worktree: Enter opens it, Esc cancel",
            &prompt,
        ],
    )?;
    Ok(picked.first().copied())
}

fn pick(entries: &[Entry], indices: &[usize]) -> Vec<Entry> {
    let found = indices.iter().filter_map(|&index| entries.get(index));
    found.cloned().collect()
}

/// Run fzf over the lines and return the indices of the lines it printed.
pub fn fzf(lines: impl Iterator<Item = String>, args: &[&str]) -> Result<Vec<usize>> {
    // The index is a hidden first field, neither shown nor searched.
    let input: String = lines
        .enumerate()
        .map(|(index, line)| format!("{index}\t{line}\n"))
        .collect();
    let mut child = Command::new("fzf")
        .args(["--delimiter=\t", "--with-nth=2.."])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("cannot run fzf, is it installed?")?;
    // The user may quit fzf before it has read everything.
    let _ = child
        .stdin
        .take()
        .expect("BUG: stdin is piped")
        .write_all(input.as_bytes());
    let output = child.wait_with_output()?;
    match output.status.code() {
        // 1: nothing matched, 130: cancelled by the user
        Some(0 | 1 | 130) => {}
        _ => bail!("fzf failed: {}", output.status),
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let index = |line: &str| line.split('\t').next()?.parse().ok();
    Ok(stdout.lines().filter_map(index).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries() -> Vec<Entry> {
        let rows = [
            ("shop/api", "main", "master"),
            ("shop/api-docs", "main", "master"),
            ("shop/website", "fast-checkout", "feature/cart"),
        ];
        rows.map(|(project, worktree, branch)| Entry {
            project: project.into(),
            worktree: worktree.into(),
            branch: branch.into(),
            path: format!("/{project}/{worktree}"),
        })
        .into()
    }

    #[test]
    fn exact_name_beats_fuzzy() {
        let found = by_project(entries(), "api").expect("BUG: filter failed");
        assert_eq!(found, entries()[..1]);
    }

    #[test]
    fn substring_beats_fuzzy() {
        let found = by_project(entries(), "PI-D").expect("BUG: filter failed");
        assert_eq!(found, entries()[1..2]);
        let found = by_worktree(entries(), "checkout").expect("BUG: filter failed");
        assert_eq!(found, entries()[2..]);
    }

    #[test]
    fn fuzzy_matches_project_worktree_and_branch() {
        let found = by_project(entries(), "wbst").expect("BUG: filter failed");
        assert_eq!(found, entries()[2..]);
        for query in ["fstchk", "cart"] {
            let found = by_worktree(entries(), query).expect("BUG: filter failed");
            assert_eq!(found, entries()[2..]);
        }
        let found = by_worktree(entries(), "nothing").expect("BUG: filter failed");
        assert!(found.is_empty());
    }
}
