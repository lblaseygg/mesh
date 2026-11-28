# Contributing to Mesh

Mesh is pre-alpha. Changes need the same checks CI runs on macOS.

## Checks

From the repository root, on the stable toolchain in `rust-toolchain.toml`:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo nextest run --workspace
```

Format in place with `cargo fmt --all`. Install cargo-nextest from <https://nexte.st/>. `cargo test --workspace` covers the same unit tests locally when nextest is unavailable. CI uses nextest.

The same three commands run inside the Linux dev container (`.devcontainer/`). That image does not run the GPUI window. The macOS job remains the required gate. See `docs/adr/0005-docker.md`.

## Branches

Name task branches `mesh/<task-id>`. The worktree manager uses that same pattern for agent checkouts. Pull requests target `main`.

## Co-authored-by

End each commit message with a `Co-authored-by` trailer for every person who should be attributed, after a blank line. The project trailer is:

```text
Co-authored-by: Luis Feliciano <luisfeli0518@gmail.com>
```

Add a separate trailer line for any other collaborator. Keep the trailers on the commit that lands. A squash merge should preserve them.

## License

By contributing, you agree that your contributions are dual-licensed under the MIT license and the Apache License, Version 2.0. Copyright for the project is held by Luis Feliciano. See `LICENSE-MIT` and `LICENSE-APACHE`.
