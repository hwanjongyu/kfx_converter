# Package Manager Distribution

This directory documents the automated package-manager manifest generation and
publishing pipeline for **kfx-converter** (`kfx-conv` CLI and `kfx-studio` GUI).

## Pipeline Overview

```mermaid
flowchart LR
    B["build (Linux, macOS, Windows)"] --> PM["package-manifests"]
    PM --> CS["checksums.txt (verified)"]
    PM --> GEN["generate_package_manifests.py --validate"]
    GEN --> RB["Homebrew Formula (.rb)"]
    GEN --> SC["Scoop Manifest (.json)"]
    GEN --> WG["WinGet Manifests (v1.6.0 YAML)"]
    RB & SC & WG --> TGZ["kfx-converter-package-manifests.tar.gz"]
    CS & TGZ & B --> REL["release (GitHub Release)"]
    REL --> PH["publish-homebrew (secret-gated)"]
    REL --> PS["publish-scoop (secret-gated)"]
    REL --> PW["publish-winget (secret-gated)"]
```

1. **`build`** compiles and packages release archives (`.tar.gz` / `.zip`) and
   per-archive `.sha256` files for `x86_64-unknown-linux-gnu`,
   `aarch64-apple-darwin`, and `x86_64-pc-windows-msvc`.
2. **`package-manifests`** combines and verifies `checksums.txt`, runs
   `scripts/generate_package_manifests.py --validate` (plus `ruby -c` when Ruby
   is present), packs `kfx-converter-package-manifests.tar.gz`, and uploads
   short-lived artifacts (`package-manifests`, `release-checksums`,
   `package-manifests-archive`). Runs on both tag pushes and `workflow_dispatch`.
3. **`release`** (tag pushes `v*.*.*` only) downloads the release archives,
   strips per-archive `*.sha256` files, downloads the combined `checksums.txt`
   and `kfx-converter-package-manifests.tar.gz`, re-verifies checksums, and
   publishes the GitHub Release.
4. **`publish-homebrew`**, **`publish-scoop`**, and **`publish-winget`** (tag
   pushes only, after `release`) run only when their corresponding secret is
   configured. When unset, each job exits `0` cleanly with a `::notice::`
   annotation so releases never fail prior to maintainer setup.

---

## One-Time Maintainer Setup

External tap/bucket repositories are **not** created automatically. Configure
the ecosystems you want to enable; unconfigured ecosystems are skipped cleanly.

### 1. Homebrew Tap (`hwanjongyu/homebrew-tap`)

1. Create a public GitHub repository named `hwanjongyu/homebrew-tap` (or
   another repo slug overridden via repository variable `HOMEBREW_TAP_REPO`),
   initialized with an initial commit (e.g., a `README.md`) before the first
   tagged release so the default branch exists.
2. Required repository layout (created/updated automatically by CI):
   ```text
   homebrew-tap/
   └── Formula/
       └── kfx-converter.rb
   ```
3. Create a fine-grained Personal Access Token (PAT) scoped **only** to the tap
   repository with permission **Contents: Read and write**.
4. Add the token to this repository's Actions secrets as
   `HOMEBREW_TAP_TOKEN`.
5. *(Optional)* Set Actions variable `HOMEBREW_TAP_REPO` (format `owner/repo`)
   to override the default `hwanjongyu/homebrew-tap`.

> **Note on `kfx-studio`:** The Homebrew Formula installs the CLI binary
> `kfx-conv` only. A Homebrew Cask for `kfx-studio` is deferred until macOS
> `.app` bundling, code signing, and notarization are implemented.

### 2. Scoop Bucket (`hwanjongyu/scoop-bucket`)

1. Create a public GitHub repository named `hwanjongyu/scoop-bucket` (or
   another repo slug overridden via repository variable `SCOOP_BUCKET_REPO`),
   initialized with an initial commit (e.g., a `README.md`) before the first
   tagged release so the default branch exists.
2. Required repository layout (created/updated automatically by CI):
   ```text
   scoop-bucket/
   └── bucket/
       └── kfx-converter.json
   ```
3. Create a fine-grained PAT scoped **only** to the bucket repository with
   permission **Contents: Read and write**.
4. Add the token to this repository's Actions secrets as
   `SCOOP_BUCKET_TOKEN`.
5. *(Optional)* Set Actions variable `SCOOP_BUCKET_REPO` (format `owner/repo`)
   to override the default `hwanjongyu/scoop-bucket`.

The generated Scoop manifest exposes both `kfx-conv.exe` and `kfx-studio.exe`,
adds a **KFX Studio** Start Menu shortcut, and configures `checkver`/`autoupdate`
against GitHub Releases and `checksums.txt`.

### 3. WinGet (`microsoft/winget-pkgs`)

1. Create a **classic** Personal Access Token (PAT) with the `public_repo`
   scope — required/recommended because `publish-winget` opens pull requests
   cross-owner against `microsoft/winget-pkgs` (fine-grained PATs generally
   cannot create cross-owner PRs on upstream repositories they are not scoped
   to).
2. *(Recommended one-time step)* Manually fork `microsoft/winget-pkgs` to the
   token owner's account once before the first tagged release to avoid a race
   condition while GitHub finishes provisioning the initial fork.
3. Add the token to this repository's Actions secrets as `WINGET_TOKEN`.
4. On tag releases, `publish-winget`:
   - Ensures `<token-owner>/winget-pkgs` exists and syncs it with upstream.
   - Skips submission cleanly if an open PR for `kfx-converter-<version>`
     already exists (idempotent re-runs).
   - Commits the Schema v1.6.0 portable multi-file manifests (`kfx-conv.exe`
     and `kfx-studio.exe`) under
     `manifests/<first>/<publisher>/<PackageName>/<version>/` and opens a PR
     against `microsoft/winget-pkgs` (`master`).
5. **Review SLA & validation:** Public PRs to `microsoft/winget-pkgs` are
   reviewed automatically by WinGet Bot (`wingetvalidate` + installer sandbox
   checks) and community moderators; merge latency is outside this repository's
   CI control.

---

## Local Generation & Verification

`scripts/generate_package_manifests.py` requires only Python 3.11+ standard
library modules (PyYAML and Ruby are used opportunistically when installed).

```bash
# Generate and validate manifests from a release checksums.txt
python3 scripts/generate_package_manifests.py \
  --version 0.1.4 \
  --repo hwanjongyu/kfx_converter \
  --checksums /path/to/checksums.txt \
  --out-dir dist/package-manifests \
  --validate

# Optional explicit Ruby syntax check
ruby -c dist/package-manifests/homebrew/Formula/kfx-converter.rb

# Run the unit test suite (including release.yml matrix cross-checks)
python3 -m unittest discover -s tests -p "test_package_manifests.py" -v
```
