# Contributing

1. Fork the repository and create a branch from `main`.
2. Make the change. Keep it small and focused.
3. Run the checks before committing:

   ```powershell
   cargo fmt
   cargo clippy --all-targets -- -D warnings
   cargo test
   cargo check --no-default-features
   ```

4. Add a test for new behavior. Settings-file edits live in `src/jsonc.rs` and `src/targets/`; anything that writes a settings file must keep every other byte of it, and undo must put back only the font value. Tests use a temporary folder and `reg::MemReg`; they must never touch the real registry, the real `C:\Windows\Fonts` or the network. Sample API responses live in `tests/fixtures/`.
5. The Windows UI font change sits behind the `system-font` feature. Try any change to it in a virtual machine or after creating a restore point.
6. Keep `README.md` (English) and `README.tr.md` (Turkish) in step.
7. Use [Conventional Commits](https://www.conventionalcommits.org/) for commit messages, for example `fix: keep trailing commas when adding a setting`.
8. Open a pull request that says what changed and why.

By contributing, you agree that your contribution is licensed under GPL-3.0.
