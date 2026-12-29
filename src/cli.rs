//! Command line of vmcode, which differs between the desktop and the VM.

use clap::Parser;

/// Fuzzy-find a git worktree on the remote host and open it in VS Code
///
/// A single match opens directly, several matches open a menu (arrows, Enter).
/// The original checkout of a project is the worktree called "main".
///
/// Configuration: ~/.config/vmcode/config.toml (created on the first run)
#[derive(Debug, Parser)]
#[command(name = "vmcode", version)]
pub struct DesktopCli {
    /// Project to look for, by its path or a part of it
    pub project: Option<String>,

    /// Worktree or branch to look for
    #[arg(conflicts_with = "tree")]
    pub worktree: Option<String>,

    /// Print the remote path (or the tree) instead of opening VS Code
    #[arg(short = 'n', long)]
    pub print: bool,

    /// Show which branch is stacked on which and pick one to open
    #[arg(short, long)]
    pub tree: bool,

    /// Stay connected to the VM and open what it asks for
    #[arg(long, exclusive = true)]
    pub service: bool,

    /// Print the bash completion script
    #[arg(long, exclusive = true)]
    pub completion: bool,

    /// Serve the named desktop; started on the VM by the service
    #[arg(long, exclusive = true, hide = true, value_name = "DESKTOP")]
    pub relay: Option<String>,

    // Used by the completion script.
    #[arg(long, exclusive = true, hide = true)]
    pub complete_projects: bool,
    #[arg(long, exclusive = true, hide = true, value_name = "PROJECT")]
    pub complete_worktrees: Option<String>,
    #[arg(long, exclusive = true, hide = true)]
    pub refresh: bool,
}

/// Open files and folders of this VM in VS Code on the desktop where you work
///
/// This is the unlocked desktop with the latest input. Every desktop must run
/// the vmcode service.
#[derive(Debug, Parser)]
#[command(name = "vmcode", version)]
pub struct VmCli {
    /// Files or folders to open
    #[arg(value_name = "FILE[:LINE[:COLUMN]]", default_value = ".")]
    pub paths: Vec<String>,

    /// Ask where to open; done anyway in a terminal when it is not clear
    #[arg(short, long, conflicts_with = "on")]
    pub ask: bool,

    /// Open on this desktop, a part of its name is enough
    #[arg(short, long, value_name = "DESKTOP")]
    pub on: Option<String>,

    /// List the connected desktops, the chosen one first
    #[arg(short = 'l', long, exclusive = true)]
    pub desktops: bool,

    /// Serve the named desktop; started by its service
    #[arg(long, exclusive = true, hide = true, value_name = "DESKTOP")]
    pub relay: Option<String>,
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn definitions_are_valid() {
        DesktopCli::command().debug_assert();
        VmCli::command().debug_assert();
    }

    #[test]
    fn parses_the_desktop_options() {
        let parse = |line: &str| DesktopCli::try_parse_from(line.split(' '));
        let cli = parse("vmcode -nt shop").expect("BUG: valid");
        assert!(cli.print && cli.tree);
        assert_eq!(cli.project.as_deref(), Some("shop"));
        let cli = parse("vmcode shop cart -n").expect("BUG: valid");
        assert!(cli.print && cli.worktree.as_deref() == Some("cart"));
        for line in ["-t shop cart", "a b c", "--unknown", "--service shop"] {
            assert!(parse(&format!("vmcode {line}")).is_err(), "{line}");
        }
    }

    #[test]
    fn parses_the_vm_options() {
        let parse = |line: &str| VmCli::try_parse_from(line.split(' '));
        assert_eq!(parse("vmcode").expect("BUG: valid").paths, ["."]);
        let cli = parse("vmcode a.rs:3 --on laptop b").expect("BUG: valid");
        assert_eq!(cli.paths, ["a.rs:3", "b"]);
        assert_eq!(cli.on.as_deref(), Some("laptop"));
        assert_eq!(parse("vmcode -- -x").expect("BUG: valid").paths, ["-x"]);
        assert!(parse("vmcode -l").expect("BUG: valid").desktops);
        for line in ["--tree", "--on", "--ask --on laptop a"] {
            assert!(parse(&format!("vmcode {line}")).is_err(), "{line}");
        }
    }
}
