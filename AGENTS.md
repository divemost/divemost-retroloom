# Agent instructions

- Read [`docs/agent-log.md`](docs/agent-log.md) before starting. It records what other agents changed, how they verified it, and the open items.
- When you finish, add a log entry at the top (newest first) and update **Open items**.
- Before handing off, run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked --all-targets`, and record the results in your entry.
- Never commit credentials, raw ScreenScraper responses, URLs with query strings, or real ROMs.
