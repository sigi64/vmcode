---
name: vmcode
description: Use as the last step whenever you write a Markdown document for the user (review, plan, report, analysis, design, notes they asked for) - open the finished file on their desktop with `vmcode FILE`, without being asked. Also use when the user asks to open or show a file, line or folder in VS Code. Not for source code edits.
---

# Open files on the user's desktop

You run on a VM; the user sits at a desktop connected to it. `vmcode` opens a
path of this VM in VS Code on that desktop.

```bash
vmcode docs/plan.md           # a file
vmcode src/main.rs:42         # a file at a line, optionally :line:column
vmcode ~/work/shop/api        # a folder, in its own window
vmcode --on laptop plan.md    # on a certain desktop, only if the user names it
```

## When to open something

Without being asked, open a document that you wrote for the user to read, once,
when it is finished. Then name its path in your reply as usual.

Open other things only when the user asks. In particular, do not open:

- source code, configuration or logs that you changed or read,
- drafts, notes to yourself and files for other agents,
- the same document again after small edits; VS Code reloads it by itself,
- a whole set of files; open the one to start with and list the others.

If you are a subagent, do not open anything. Report the path to the agent that
started you.

Every call takes the user's screen, so when in doubt, only name the path.

## When it fails

`vmcode` exits with 0 and prints the desktop on which it started VS Code. It
picks the desktop where the user works by itself; `vmcode --desktops` lists the connected ones. Never use
`--ask`, it waits for a person at a menu. Otherwise:

- `no desktop is connected`: every desktop is off or offline. Tell the user
  the path and go on. Do not retry in a loop and do not try to repair it.
- `cannot open ...`: the path does not exist; check it.

Success means that VS Code was started, not that the user has read the file.
