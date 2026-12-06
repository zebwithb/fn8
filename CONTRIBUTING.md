# Contributing

Issues and pull requests are welcome.

1. Set up the build: [docs/dev-setup.md](docs/dev-setup.md).
2. Before a pull request, run:
   ```
   cargo fmt --all --check
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   cd ui && bun run check && bun test
   ```
3. GPU tests are `#[ignore]`; run them with `-- --ignored` on an NVIDIA PC.

fn8's main goal is a low FPS cost while recording. Changes to the recorder must not add work during play.

To add a game, or a program that is not a game, to the game index, read [docs/games.md](docs/games.md), section "Add a game to the index".
Each new file name in `crates/fn8-games/index.toml` needs a public source in the pull request.

By contributing, you agree that your work is licensed as MIT OR Apache-2.0.
