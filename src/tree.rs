//! Which branch is stacked on which one.

use anyhow::{Context, Result};

/// A branch of the project, as listed by `branches.sh`.
#[derive(Debug)]
struct Branch {
    name: String,
    commit: String,
    /// Commits in the whole history of the branch.
    total: usize,
    ahead: usize,
    behind: usize,
    /// All branches contained in this one, itself included.
    contains: Vec<String>,
}

/// One line of the drawn tree.
#[derive(Debug, PartialEq)]
pub struct Node {
    /// Lines that connect the branch to its parent.
    pub graph: String,
    pub branch: String,
    /// Commits on top of the parent and commits missing from the trunk.
    pub note: String,
}

/// Draw the tree of the listed branches, the trunk first.
pub fn draw(listing: &str) -> Result<Vec<Node>> {
    let mut lines = listing.lines();
    let trunk = lines.next().context("no branches listed")?;
    let branches: Vec<Branch> = lines.filter_map(parse).collect();
    let parents: Vec<_> = branches
        .iter()
        .map(|branch| parent(&branches, branch))
        .collect();
    let mut nodes = vec![Node {
        graph: String::new(),
        branch: trunk.to_owned(),
        note: String::new(),
    }];
    draw_children(&branches, &parents, None, "", &mut nodes);
    Ok(nodes)
}

fn parse(line: &str) -> Option<Branch> {
    let mut fields = line.split('\t');
    Some(Branch {
        name: fields.next()?.to_owned(),
        commit: fields.next()?.to_owned(),
        total: fields.next()?.parse().ok()?,
        ahead: fields.next()?.parse().ok()?,
        behind: fields.next()?.parse().ok()?,
        contains: fields.next()?.split(' ').map(str::to_owned).collect(),
    })
}

/// The closest branch below this one; `None` stands for the trunk.
fn parent(branches: &[Branch], branch: &Branch) -> Option<usize> {
    let below = |other: &Branch| {
        // Branches of the trunk's own history are not part of a stack, and
        // branches on the same commit are stacked by name.
        other.ahead > 0
            && branch.contains.contains(&other.name)
            && (other.commit != branch.commit || other.name < branch.name)
    };
    let candidates = branches
        .iter()
        .enumerate()
        .filter(|(_, other)| below(other));
    candidates
        .max_by_key(|(_, other)| (other.total, &other.name))
        .map(|(index, _)| index)
}

fn draw_children(
    branches: &[Branch],
    parents: &[Option<usize>],
    parent: Option<usize>,
    indent: &str,
    nodes: &mut Vec<Node>,
) {
    let children: Vec<_> = (0..branches.len())
        .filter(|&index| parents[index] == parent)
        .collect();
    for (position, &index) in children.iter().enumerate() {
        let last = position + 1 == children.len();
        let branch = &branches[index];
        let commits = match parent {
            Some(parent) => branch.total - branches[parent].total,
            None => branch.ahead,
        };
        let mut note = format!("+{commits}");
        // Only the bottom of a stack can be rebased onto the trunk.
        if parent.is_none() && branch.ahead == 0 {
            note = "merged".to_owned();
        } else if parent.is_none() && branch.behind > 0 {
            note += &format!(" ({} behind)", branch.behind);
        }
        nodes.push(Node {
            graph: format!("{indent}{}", if last { "└─" } else { "├─" }),
            branch: branch.name.clone(),
            note,
        });
        let indent = format!("{indent}{}", if last { "  " } else { "│ " });
        draw_children(branches, parents, Some(index), &indent, nodes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_stacked_branches() {
        let listing = "main\n\
            a\tc1\t12\t2\t3\ta main \n\
            b\tc2\t15\t5\t3\ta b main \n\
            c\tc3\t16\t6\t3\ta b c main \n\
            d\tc4\t13\t3\t3\ta d main \n\
            old\tc5\t9\t0\t4\told \n\
            same\tc3\t16\t6\t3\ta b c same main \n";
        let nodes = draw(listing).expect("BUG: valid listing");
        let lines: Vec<_> = nodes
            .iter()
            .map(|node| format!("{}{} {}", node.graph, node.branch, node.note))
            .collect();
        assert_eq!(
            lines,
            [
                "main ",
                "├─a +2 (3 behind)",
                "│ ├─b +3",
                "│ │ └─c +1",
                "│ │   └─same +0",
                "│ └─d +1",
                "└─old merged",
            ]
        );
    }
}
