# Changelog

All notable changes to Uggla are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/). One version number is used everywhere: the binaries,
`/healthz`, the web app, the packages and the git tag (`scripts/check-version.sh` enforces it).

## [0.1.0-beta.1] - Unreleased

First public beta, for Linux. Install the `.deb` (Debian 12+, Ubuntu 22.04+) or the signed
`.tar.gz`, then open <http://127.0.0.1:8081>. See [docs/beta.md](docs/beta.md) for what works,
what does not yet, and how to report a problem.

### Added

- `uggla` Debian package: the server, the web app with sign-in, a hardened systemd unit, and
  maintainer scripts that create the service user and its secrets. `apt remove` keeps your data;
  `apt purge` deletes it.
- `install.sh uninstall` (keeps data) and `uninstall --purge` for the tarball.
- Settings → Models shows when an EU-resident server blocks the chosen provider, and lets an owner
  accept the provider's unverified data retention (recorded and audited as a ZDR waiver) or
  withdraw it.
- Settings → General → About shows the server version and copies details for a bug report.
- `uggla-server --help` and `--version`; `/healthz` reports the version.
- Bot computers can run on Podman (`UGGLA_SANDBOX=podman`) as well as Docker.
- The release workflow builds, signs and publishes the Linux tarball, the `.deb`, SBOMs and
  build provenance, and pushes the signed guest image.

### Changed

- With no `UGGLA_DB_PATH`, the database lives in the per-user data folder
  (`$XDG_DATA_HOME/uggla`, else `~/.local/share/uggla`). An existing `./uggla-local.db` in the
  working directory is still used.
- Logs are readable lines on a terminal and JSON otherwise (`UGGLA_LOG_FORMAT` overrides); the
  default level is `info`.
- A run blocked by data residency now says why and what to do, instead of `ZdrUnverified`.
- A database that cannot be unlocked explains the missing keychain and `UGGLA_DB_PASSPHRASE`.

### Fixed

- A ZDR waiver recorded for a provider was ignored by the run's residency guard, so EU runs stayed
  blocked.
- Stopping the service (`systemctl stop`, Ctrl-C) now drains open requests for up to 10 seconds
  instead of dropping them; interrupted runs resume from their last step on the next start.
- The web app no longer shows a blank page when a screen fails to render; it offers to reload.
