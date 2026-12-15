# Building Zipturn

## Windows x64

Install rustup, the MSVC C++ build tools and the Windows SDK. Run these commands in PowerShell from the repository root. Rustup reads the version from [rust-toolchain.toml](rust-toolchain.toml).

```powershell
rustup show active-toolchain
rustup component add clippy rustfmt
cargo fmt --all -- --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked
cargo build --release --locked
cargo run --release --locked
```

The default build output is `target\release\zipturn.exe`. To start with a local archive, pass the path after `--` in the run command.

## Test a change

- Run `cargo test --release --locked --test workflows` for extraction, rollback and Windows path handling.
- Run `cargo test --release --locked --test drag` for selections and staging. The Shell integration tests in `cargo test --release --locked --lib` hand a file and directory to a Windows folder drop target inside a temporary directory.
- Run `cargo test --release --locked --test formats` for password handling and the system GZip reader. Native format tests require a Windows build with the relevant codecs in `archiveint.dll`.
- Run `cargo test --release --locked --test content` for previews, project filtering and corrupt data.

For additional archive formats, pass paths to your own synthetic samples. Use one invocation for valid samples and a separate one for an invalid sample.

```powershell
cargo run --release --locked --example verify_archives -- "sample.7z" "sample.tar.gz"
```

The verifier reads each entry, extracts into a temporary directory, checks sizes, requests previews and runs undo. It exits with an error on failure. Confirm that invalid samples fail for the intended reason and leave no unexpected files. For content-sensitive changes compare the actual bytes in a regression test.

## Manual checks

1. Use a disposable folder with duplicate names, an empty subfolder and Unicode text. Test ordinary ZIP creation and project mode separately.
2. Open the ZIP, preview an image and a text file, then search and sort. Check that the selected entries stay selected after sorting.
3. Drag a single file, a group and a whole folder into a second disposable folder in Explorer. Verify names, bytes and empty directories. Compare with copying and pasting. Do not use personal folders or clipboard data.
4. Extract to a folder containing a different version of one file. Check skip, confirmed replacement and undo. Edit an extracted file before trying undo again. Confirm the edit survives.
5. For UI work, check both languages, narrow and wide layouts, and keyboard navigation. Scope registration tests to a disposable account.

## Release checklist

- Confirm the release request, target commit and [Windows checks](.github/workflows/windows.yml). Match the package version in `Cargo.toml`, Windows resources, release notes and tag. Review the dependency notices if the lockfile changed.
- Run the checks above. Use PowerShell 7 and `./scripts/package.ps1 -Destination ./dist` with a fresh output directory. The script builds the Windows executable, checks its version and local build paths, creates the portable ZIP with license notices and writes SHA-256 checksums.
- Inspect the package contents and launch the release executable with a synthetic archive. Verify that the tag points at the reviewed commit. Publish the release with its matching changelog, executable, ZIP and checksum file.
- Download the published assets and compare their hashes and contents. Put the next patch's unreleased heading in the changelog on the main branch. Keep released tags and artifacts unchanged.
