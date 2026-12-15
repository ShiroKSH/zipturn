# Contributing to Zipturn

A small archive that reproduces a problem is often the most useful contribution. Reports in English or Russian are welcome.

## Report an archive that fails

[Open a report](https://github.com/ShiroKSH/zipturn/issues/new/choose) with your Zipturn version, Windows build, archive format and the program that created it. Explain whether the failure occurs during browsing, preview, testing, extraction, drag and drop or undo.

If possible, reproduce with a few invented filenames and one short text file. Include the steps to create that sample. Remove personal paths and never upload private archives or passwords. Use [private reporting](SECURITY.md) for security issues.

## Make a change

1. Read the [development guide](DEVELOPMENT.md). Fork the project and create a topic branch.
2. Identify one observable behavior. Add a focused regression test or a short manual reproduction for a UI change.
3. Work in a temporary directory. For changes to file writes, check collisions, cancellation and rollback. For selection changes, test nested folders, repeated names and filtered results.
4. Run formatting, Clippy, tests and a release build using the commands in the development guide.
5. Open a pull request explaining the previous behavior, the change and how you verified it. For UI changes, include a screenshot with sample files and both language states when text layout changes.

Keep related code, tests and documentation together. Please leave version changes and release tags to the maintainer. Update the unreleased section of [CHANGELOG.md](CHANGELOG.md) for user-visible changes.

## Useful first contributions

- Add a small regression test for a filename or archive layout that behaves differently in Explorer.
- Verify a Windows build and archive variant that has limited test coverage. Record the tool version, compression method and result.
- Improve a Russian or English error message so it tells the user what happened to their files and what they can do next.

Please follow the [community guidelines](CODE_OF_CONDUCT.md). Contributions to Zipturn are distributed under the project's [MIT license](LICENSE).
