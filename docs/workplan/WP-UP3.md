# WP-UP3: install and update from GitHub Releases, signed

Lane: Opus 5.5, thinking high (omp). Wave 3. Depends on: WP-UP1, WP-UP2 (merged). Repository: https://github.com/zebwithb/fn8 (public, MIT OR Apache-2.0).

## Goal

The owner wants fn8 on friends' PCs: "let's release it on github, follow best practices for open-source, super concise descriptions". Today fn8 updates only from a local folder on the owner's PC (`%LOCALAPPDATA%\fn8\updates`, filled by `scripts/publish.ps1`), and a friend installs from a release zip with `install.cmd`.

Make fn8 install and update from GitHub Releases, safely:

1. A friend downloads one small `fn8-setup.exe` from the release, runs it, and gets fn8 installed with the `fn8` shortcut.
2. The installed app finds new releases by itself (at start and once an hour; owner: "automatic check doesn't have to be so often") and with the `Check` button, and downloads only the files that changed.
3. Every update is signed. fn8 installs only files listed in a manifest that carries a valid Ed25519 signature of the owner's release key. A compromised release, GitHub account or download cannot install other code.

Rules that stay: the recorder never touches the network. Only the app and the updater contact `github.com` and `api.github.com` (and GitHub's download host), only for updates, and send no user data. The FPS cost stays fn8's main goal: no update work while a game runs. The UI look is design v2: black and white, square corners, few words (labels of 1 to 3 words, explanations in a `?` tooltip).

## Your files

- `crates/fn8-update/**` (new binary `fn8-setup` in this crate is fine)
- `crates/fn8-ui/**`, `ui/src/**`, `ui/scripts/**`
- `crates/fn8-types/src/config.rs`: only a new `updates` section with `check_online: bool` (default true), with the config writer in `crates/fn8-ui/src/config_store.rs`, the TypeScript type, the contract test and the config fixture
- `scripts/publish.ps1`, `scripts/release.ps1`, `docs/install.md`, `README.md` (only the Install section), `design/v2/spec.md` (only the update rows)

Workspace dependencies added for you: `ureq` 3.6 (HTTPS) and `ed25519-dalek` 3.0 (signatures). Read-only: everything else.

## Deliver

1. **Signing:** `fn8-update --keygen <file>` makes an Ed25519 key pair (private key file with `0600`-like protection: user-only ACL), prints the public key. The updater has the release public key as a constant (`TRUSTED_KEYS`, a list so a key can be rotated). `--pack` writes `manifest.sig` (signature of the exact `manifest.json` bytes) when given `--key <file>`. Every package (local folder or GitHub) is verified: signature first, then the SHA-256 of every file. Tests use a test key; the integrator generates the real key and sets the constant after merge.
2. **Release layout** (`scripts/release.ps1`): assets `manifest.json`, `manifest.sig`, `fn8-setup.exe`, the full zip `fn8-<version>-windows-x64.zip` (with `install.cmd`), and each package file as an asset named by its SHA-256 (content-addressed, so folders flatten safely). Concise notes from the manifest.
3. **Online check:** `https://github.com/zebwithb/fn8/releases/latest/download/manifest.json` and `.sig` (no API rate limit). A newer, validly signed release shows the existing `Update ready` info bar. `Install` downloads the changed files into a staging package (unchanged files are copied from the installed app), verifies everything, then runs the existing update and rollback path. Progress in the info bar; Cancel; a failed download changes nothing.
4. **fn8-setup.exe:** small; downloads the latest signed release into a staging folder, verifies, installs with the existing install code (shortcut), starts fn8. Clear one-line errors (no internet, signature invalid).
5. **Opt-out:** Settings > App row `Online check` (switch, `?` tooltip: `Looks for new fn8 releases on GitHub.`). Off = no network at all; the `Check` button still works on click.
6. `docs/install.md` and the README Install section: `fn8-setup.exe` first, the zip as the alternative. Short.

## Rules

COMMON.md applies. Tests never contact the real GitHub: serve a fake release from a local HTTP server in the test (127.0.0.1), with test keys. Never touch the real install folder, updates folder, shortcuts or the owner's running fn8. No sound, no visible windows.

## Acceptance (fail when a limit is exceeded)

1. Signature tests: a valid package installs; a changed manifest, a wrong key, a missing `.sig` or a file with a wrong SHA-256 is refused, and nothing changes.
2. Online update end to end against the local fake release: A installed, B released with 2 changed files: exactly those 2 files are downloaded (count the requests), B runs, rollback still works when B's recorder does not answer.
3. `fn8-setup.exe` end to end against the fake release into a temp install root: installed, shortcut made in a temp shortcut folder.
4. `check_online = false`: no HTTP request at start or hourly (test with the fake server's request count).
5. `cargo clippy -p fn8-update -p fn8-ui -p fn8-types --all-targets -- -D warnings`, `cargo test` for those crates, `bun run check`, `bun test`, `bun run design-check` pass.
6. Final report: the release asset list of a dry run, the request counts, and a headless screenshot of Settings > App with `Online check`.
