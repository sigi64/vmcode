---
name: vmcode
description: Open a file, line or folder of this VM in VS Code on the user's desktop with `vmcode FILE`. Use only when the user asks to open or show something in VS Code or on their desktop. Never open anything on your own, not even a document you have just written for them.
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

Only when the user asks for it. Every call takes over the user's screen, so
finishing a document, a review or a code change is no reason to open it: name
its path in your reply instead.

A request covers what it names, once. "Write the plan and open it" means that
one plan; do not open later versions or other files because of it. When the
request fits many files, open the one to start with and list the others.

If you are a subagent, do not open anything. Report the path to the agent that
started you.

## When it fails

`vmcode` exits with 0 and prints the desktop on which it started VS Code. It
picks the desktop where the user works by itself; `vmcode --desktops` lists the
connected ones. Never use `--ask`, it waits for a person at a menu. Otherwise:

- `no desktop is connected`: every desktop is off or offline. Tell the user
  the path and go on. Do not retry in a loop and do not try to repair it.
- `cannot open ...`: the path does not exist; check it.

Success means that VS Code was started, not that the user has read the file.
