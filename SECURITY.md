# Security policy

## Report privately

[Open a private security advisory](https://github.com/ShiroKSH/zipturn/security/advisories/new) for an issue involving writes outside the chosen folder, unintended execution, exposure of private data, or loss of original files. Please keep sensitive examples out of public issues and pull requests.

Include your Zipturn version, Windows build, archive type, the action you took and what changed on disk. A small synthetic reproduction is ideal. Never send account credentials, private archives or real passwords.

## What to preserve

If recovery fails, stop writing to the destination. Record the recovery folder shown by the app. Preserve the archive and any remaining backup folder. Keep Zipturn open while checking a possible undo. The application stores replacement backups only for the current session.

## Scope

Reports against the latest release are the priority. Include the version if you are using an earlier build. Zipturn uses the Windows system archive library for additional formats. For those reports, include the Windows build and, if available, the output of `tar --version`.

Testing an archive reads its data. It does not determine whether its contents are safe to run. The project packing exclusions do not inspect file contents for secrets.
