# Contributing to Multus

Thanks for your interest. This guide covers setting up the project, the checks
a change needs to pass, and how the codebase is organised.

## Prerequisites

[Rust](https://rustup.rs/) 1.85 or newer (edition 2024). Cargo ships with it,
and no other system libraries are required.

## Getting started

```bash
git clone https://github.com/raytrifeno/Multus-CLI.git
cd Multus-CLI
cargo build
cargo test
```

## Before opening a pull request

All four of these must pass:

```bash
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test --locked
cargo build --release
```

## Project layout

```text
src/
  cli.rs         Argument and subcommand definitions
  main.rs        Entrypoint and command dispatch
  commands/      Thin handlers, one file per user-facing feature
  core/          Reusable document and image logic, no UI ownership
  core/pdf/      PDF operations, one file per feature
  ui/            Terminal UI helpers
  updater/       Version check, update, and uninstall internals
```

Handlers in `commands/` collect input and print results. Anything reusable
belongs in `core/`, which never prompts and never owns UI.

## Testing PDF changes

Unit tests build small PDFs in memory, which is enough for structure but not
for how a page actually renders. A change to compression, watermarking,
merging, or reordering should also be checked against a real document:

- Confirm the page count and that the file opens without repair warnings.
- Compare extracted text before and after.
- Render pages to images and look at them, especially where transparency,
  soft masks, or inherited page attributes are involved.

Say in the pull request which document you tested against and what you
compared.

## Pull requests

- One logical change per pull request.
- Describe what changed, why, and how you verified it.
- Add or update tests for any behaviour change. A bug fix should come with a
  test that fails without it.
- Reference the related issue if there is one.

## Reporting bugs and requesting features

Use the GitHub issue templates. Include the exact command you ran and the
version from `multus --version`.

## License

By contributing, you agree that your contributions are licensed under the
[MIT License](LICENSE).
