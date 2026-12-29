# Contributing

Fork the repository and open a pull request against `main`. It is merged once
the CI passes and @sigi64 has approved it. For a larger change, open an issue
first.

Run the same checks as the CI before you push; the tests need `fzf`:

```bash
cargo fmt --check
cargo clippy --locked --all-targets -- -Dwarnings
cargo test --locked
```

The CI cannot test the parts that need a VM and VS Code. Say in the pull request
how you tried those.
