# Technical Specification: Stage 1 — Package Manager Distribution Automation (Homebrew Tap, Scoop Bucket, WinGet)

- **Status:** Proposed (Phase 1 Spec — Awaiting Approval)
- **Date:** 2026-12-21
- **Target Crate:** `kfx-converter` v`0.1.4` (`Cargo.toml`, Rust edition 2024)
- **License:** MIT (`LICENSE`; see Section 10 for optional `Cargo.toml` follow-up)
- **Scope:** Manifest generator, unit tests, release/CI workflow wiring, and maintainer/user documentation. **No Rust source or `Cargo.toml` changes.**

---

## 1. Background & Verified Repository Facts

Every path, target, archive layout, and Action SHA in this specification is grounded in the current repository state:

| Item | Verified Fact | Source |
| :--- | :--- | :--- |
| Crate name / version | `kfx-converter` / `0.1.4` (edition `2024`) | `Cargo.toml` L2–4 |
| Binaries & features | `kfx-conv` (`required-features = ["cli"]`, default feature), `kfx-studio` (`required-features = ["gui"]`) | `Cargo.toml` L12–20, L35–38 |
| CLI `--version` output | Clap `#[command(name = "kfx-conv")]` + `#[command(version)]` prints `kfx-conv <version>` | `src/main.rs` L23–26 |
| License file | MIT License (`LICENSE` exists at repo root; `Cargo.toml` currently omits `license = "MIT"`) | `LICENSE` L1–10, `Cargo.toml` L1–6 |
| Release workflow triggers | `push.tags: ['v*.*.*']`, `workflow_dispatch` | `.github/workflows/release.yml` L3–7 |
| Release top-level permissions | `contents: read` (`release` job overrides to `contents: write`) | `.github/workflows/release.yml` L13–14, L223–224 |
| Release jobs | `lint-and-audit`, `test`, `build`, `release` | `.github/workflows/release.yml` L20, L67, L97, L218 |
| Release build matrix | `x86_64-unknown-linux-gnu` (`tar.gz`, `ubuntu-24.04`), `aarch64-apple-darwin` (`tar.gz`, `macos-latest`), `x86_64-pc-windows-msvc` (`zip`, `windows-latest`) | `.github/workflows/release.yml` L104–114 |
| Unix archive layout | `kfx-converter-<target>.tar.gz` containing `kfx-converter-<target>/{kfx-conv,kfx-studio,README.md,LICENSE}` + `.sha256` | `.github/workflows/release.yml` L164–183 |
| Windows archive layout | `kfx-converter-x86_64-pc-windows-msvc.zip` containing `kfx-converter-x86_64-pc-windows-msvc\{kfx-conv.exe,kfx-studio.exe,README.md,LICENSE}` + `.sha256` (lowercase SHA-256) | `.github/workflows/release.yml` L185–207 |
| Release checksums & publish | Combines `*.sha256` (`tr -d '\r'`, `LC_ALL=C sort -k2`) into `checksums.txt`, checks `sha256sum -c checksums.txt`, removes `*.sha256`, publishes `artifacts/*` via `softprops/action-gh-release` | `.github/workflows/release.yml` L233–251 |
| CI workflow | `lint-and-format` job runs on `ubuntu-24.04` when `github.event_name != 'schedule'` | `.github/workflows/ci.yml` L27–53 |
| Existing docs sections | `README.md`: `## 📦 Project Structure` (L76–166), `## 🚀 Installation & Building` (L170–211). `docs/CLI_GUIDE.md`: `## 1. Synopsis` (L7) | `README.md`, `docs/CLI_GUIDE.md` |
| Directory state | `tests/` and `docs/specs/` exist; `scripts/` and `packaging/` do not exist yet | Workspace listing |
| Local verification tooling | Python `3.12.3`, Ruby `4.0.10`, PyYAML `6.0.1` | Host environment |

### Pinned GitHub Action SHAs (Strictly Preserved)

No new third-party GitHub Actions may be introduced. All workflow steps added or edited must reuse these exact pinned SHAs:

- `actions/checkout@11d5960a326750d5838078e36cf38b85af677262 # v4`
- `actions/upload-artifact@ea165f8d65b6e75b540449e92b4886f43607fa02 # v4`
- `actions/download-artifact@d3f86a106a0bac45b974a628896c90dbdf5c8093 # v4`
- `softprops/action-gh-release@3bb12739c298aeb8a4eeaf626c5b8d85266b0e65 # v2`

---

## 2. Goals & Non-Goals

### Goals
1. Deterministically generate valid package-manager manifests for **Homebrew**, **Scoop**, and **WinGet** directly from a release `checksums.txt` and semver version.
2. Validate generated manifests locally (in `tests/` and `--validate`) and in CI (`ci.yml` + `release.yml`) before any release is published.
3. Attach `kfx-converter-package-manifests.tar.gz` and `checksums.txt` to every GitHub Release.
4. Automatically publish/PR manifests to Homebrew Tap, Scoop Bucket, and `microsoft/winget-pkgs` **only when** the corresponding maintainer secret is configured, succeeding cleanly with a notice otherwise.
5. Keep all workflows hardened against script injection, token leakage, and unpinned supply-chain actions.

### Non-Goals (Out of Scope)
- Modifying Rust source code, `Cargo.toml`, or `Cargo.lock` (see Section 10 for optional `license = "MIT"` follow-up).
- macOS `.app` bundling, code signing, or notarization (required before a Homebrew Cask for `kfx-studio`).
- Windows Authenticode signing or MSI/NSIS installers.
- Other package managers (`cargo-binstall`, AUR, Snap, Flatpak, Chocolatey, Nix).
- Creating external repositories (`homebrew-tap`, `scoop-bucket`) automatically — maintainers create those manually per `packaging/README.md`.

---

## 3. Architecture Overview

```mermaid
flowchart LR
    B["build matrix (Linux, macOS, Windows)"] --> PM["package-manifests job"]
    PM --> CS["checksums.txt (verified)"]
    PM --> GEN["generate_package_manifests.py --validate"]
    GEN --> RB["Homebrew Formula (.rb)"]
    GEN --> SC["Scoop Manifest (.json)"]
    GEN --> WG["WinGet Manifests (v1.6.0 YAML)"]
    RB & SC & WG --> TGZ["kfx-converter-package-manifests.tar.gz"]
    CS & TGZ & B --> REL["release job (GitHub Release)"]
    REL --> PH["publish-homebrew (secret-gated)"]
    REL --> PS["publish-scoop (secret-gated)"]
    REL --> PW["publish-winget (secret-gated)"]
```

### Architecture Decision Records (ADRs)

- **ADR-1 — Pure Python 3 stdlib generator vs. GoReleaser / third-party Actions:**
  - *Decision:* Implement `scripts/generate_package_manifests.py` using only the Python 3 standard library.
  - *Why:* Eliminates new third-party `uses:` dependencies, keeps the supply chain minimal, runs identically on developer machines and `ubuntu-24.04` runners, and produces byte-deterministic output without external config frameworks.
- **ADR-2 — Secret-gated publish jobs using step-level `env:` checks:**
  - *Decision:* Gate `publish-homebrew`, `publish-scoop`, and `publish-winget` via `env:` inspection inside the job (exiting `0` with `::notice::` when the secret is unset), rather than job-level `if: secrets.X != ''`.
  - *Why:* GitHub Actions disallows referencing `secrets.*` in job-level `if:` expressions. Checking inside the step ensures tag releases succeed cleanly before maintainers provision external tap/bucket tokens, and still fail loudly on real git/API errors once a token *is* provided.
- **ADR-3 — CLI-only Homebrew Formula vs. Cask:**
  - *Decision:* Emit a Homebrew Formula installing `kfx-conv` into `bin` (omitting `kfx-studio`).
  - *Why:* Current release tarballs ship raw binaries rather than a signed `.app` bundle. Installing `kfx-conv` as a Formula is idiomatic Homebrew and directly testable with `shell_output("#{bin}/kfx-conv --version")`. A `kfx-studio` Cask is deferred until macOS `.app` bundling/notarization exists.
- **ADR-4 — WinGet portable multi-file manifest (Schema `1.6.0`):**
  - *Decision:* Target WinGet Manifest Schema `1.6.0` with `InstallerType: zip`, `NestedInstallerType: portable`, and `NestedInstallerFiles` covering both `kfx-conv.exe` and `kfx-studio.exe`.
  - *Why:* Schema `1.6.0` cleanly describes multi-binary portable zip archives without requiring an installer executable, exposes both CLI and GUI aliases (`kfx-conv`, `kfx-studio`), and is broadly supported by `winget` and `microsoft/winget-pkgs` validation.
- **ADR-5 — Version resolution via `tomllib` on `workflow_dispatch`:**
  - *Decision:* In `package-manifests`, resolve version from `${GITHUB_REF_NAME#v}` on tag pushes and from `Cargo.toml` via Python 3 stdlib `tomllib` on `workflow_dispatch`.
  - *Why:* Avoids installing the Rust toolchain in `package-manifests` (fast job, minimal surface) and parses TOML properly instead of brittle regexes (`tomllib` is stdlib in Python 3.11+, verified `3.12.3` locally and available on `ubuntu-24.04`). On tag pushes, `lint-and-audit` already enforces tag-vs-`Cargo.toml` parity (`.github/workflows/release.yml` L35–45).
- **ADR-6 — `release` job depends on `package-manifests`, publish jobs depend on `release`:**
  - *Decision:* Chain `build -> package-manifests -> release -> publish-{homebrew,scoop,winget}`.
  - *Why:* Validates manifests and computes `checksums.txt` once before creating the GitHub Release, attaches `kfx-converter-package-manifests.tar.gz` to the release, and guarantees external PRs/commits never reference download URLs that return 404.

---

## 4. Deliverable 1: `scripts/generate_package_manifests.py`

Pure Python 3 (`>=3.11` stdlib only; no third-party imports, executable with `#!/usr/bin/env python3`).

### 4.1 CLI Interface

| Flag | Required | Default | Validation / Behavior |
| :--- | :---: | :--- | :--- |
| `--version <X.Y.Z>` | Yes | — | Strict bare semver without leading `v`: `^\d+\.\d+\.\d+([-.][0-9A-Za-z.]+)?$` |
| `--repo <owner/repo>` | No | `hwanjongyu/kfx_converter` | Regex: `^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$`; reject `..` segments |
| `--checksums <path>` | Yes | — | Existing readable file containing SHA-256 lines |
| `--out-dir <path>` | Yes | — | Output root directory (created with `parents=True, exist_ok=True`) |
| `--validate` | No | `False` | Run built-in post-generation validation; exit non-zero on failure |

Exit codes: `0` on success, non-zero (with diagnostic to `stderr`) on any input, parsing, or validation error.

### 4.2 `checksums.txt` Parsing Rules

- Read UTF-8 text (`errors="strict"`), splitting on `\r?\n`.
- Ignore blank / whitespace-only lines.
- Each non-blank line must match `^([0-9a-fA-F]{64}) [ *](.+)$`:
  - Supports standard GNU coreutils text (`  `) and binary (` *`) separators.
  - Rejects malformed lines, hashes shorter/longer than 64 hex chars, or non-hex characters.
- Filename safety validation (reject with clear error):
  - Empty string, leading `-`, NUL bytes (`\x00`), path separators (`/` or `\`), or `..` components.
  - Duplicate filenames (exact duplicate entries in `checksums.txt`).
- Normalize stored digests to **lowercase** hex internally.
- Target mapping:
  - **Required targets** (error if any is missing):
    - `aarch64-apple-darwin` -> `kfx-converter-aarch64-apple-darwin.tar.gz`
    - `x86_64-unknown-linux-gnu` -> `kfx-converter-x86_64-unknown-linux-gnu.tar.gz`
    - `x86_64-pc-windows-msvc` -> `kfx-converter-x86_64-pc-windows-msvc.zip`
  - **Optional targets** (included automatically when present, omitted cleanly when absent):
    - `x86_64-apple-darwin` -> `kfx-converter-x86_64-apple-darwin.tar.gz`
    - `aarch64-unknown-linux-gnu` -> `kfx-converter-aarch64-unknown-linux-gnu.tar.gz`
- Extra unrelated filenames in `checksums.txt` (e.g., `kfx-converter-package-manifests.tar.gz`) are ignored during target lookup after passing format/safety/duplicate validation.

### 4.3 Shared Constants & URL Scheme

- Download URL template:
  `https://github.com/<repo>/releases/download/v<version>/kfx-converter-<target>.<ext>`
- Description:
  `"High-performance native EPUB to Amazon KFX converter written in Rust"`
- Homepage:
  `"https://github.com/<repo>"`
- License:
  `"MIT"`

### 4.4 Output A — Homebrew Formula

Path: `<out-dir>/homebrew/Formula/kfx-converter.rb`

Structure requirements:
- `class KfxConverter < Formula`
- `desc`, `homepage`, `version "<version>"`, `license "MIT"`
- `on_macos` block:
  - `on_arm`: `url` + lowercase `sha256` for `aarch64-apple-darwin`
  - `on_intel`: **only emitted if** `x86_64-apple-darwin` is present in checksums
- `on_linux` block:
  - `on_intel`: `url` + lowercase `sha256` for `x86_64-unknown-linux-gnu`
  - `on_arm`: **only emitted if** `aarch64-unknown-linux-gnu` is present in checksums
- `def install`:
  - `bin.install "kfx-conv"`
  - `doc.install "README.md" if File.exist?("README.md")`
  - Do **not** manually `doc.install "LICENSE"`; Homebrew automatically installs `LICENSE` from the extracted archive root as a prefix metafile.
- `test do`:
  - `assert_match version.to_s, shell_output("#{bin}/kfx-conv --version")`
- Escape any interpolated Ruby string values safely (defensive escaping of `\` and `"`).
- Note on archive layout: Homebrew auto-strips the single top-level directory `kfx-converter-<target>/` when unpacking `.tar.gz`, so `kfx-conv` and `README.md` sit directly in the build root.

### 4.5 Output B — Scoop Manifest

Path: `<out-dir>/scoop/bucket/kfx-converter.json`

Serialized via `json.dumps(..., indent=2) + "\n"` (UTF-8, LF):

```json
{
  "version": "<version>",
  "description": "High-performance native EPUB to Amazon KFX converter written in Rust",
  "homepage": "https://github.com/<repo>",
  "license": "MIT",
  "architecture": {
    "64bit": {
      "url": "https://github.com/<repo>/releases/download/v<version>/kfx-converter-x86_64-pc-windows-msvc.zip",
      "hash": "<lowercase-sha256>",
      "extract_dir": "kfx-converter-x86_64-pc-windows-msvc"
    }
  },
  "bin": [
    "kfx-conv.exe",
    "kfx-studio.exe"
  ],
  "shortcuts": [
    [
      "kfx-studio.exe",
      "KFX Studio"
    ]
  ],
  "checkver": "github",
  "autoupdate": {
    "architecture": {
      "64bit": {
        "url": "https://github.com/<repo>/releases/download/v$version/kfx-converter-x86_64-pc-windows-msvc.zip"
      }
    },
    "hash": {
      "url": "$baseurl/checksums.txt",
      "find": "([0-9a-fA-F]{64})\\s+kfx-converter-x86_64-pc-windows-msvc\\.zip"
    }
  }
}
```

### 4.6 Output C — WinGet Manifests (Schema v1.6.0)

#### Directory & Identifier Derivation
Split `--repo` into `owner` and `repo_name`:
- `publisher = owner`
- `first_letter = publisher[0].lower()` (validated ASCII `[a-z0-9]`)
- `package_name = "".join(part[:1].upper() + part[1:] for part in re.split(r"[-_.]+", repo_name) if part)`
- `package_id = f"{publisher}.{package_name}"`
- For default `hwanjongyu/kfx_converter`:
  - `publisher = "hwanjongyu"`
  - `package_name = "KfxConverter"`
  - `package_id = "hwanjongyu.KfxConverter"`
  - Output dir: `<out-dir>/winget/manifests/h/hwanjongyu/KfxConverter/<version>/`

#### Generated Files (UTF-8, LF, trailing newline)

1. **`<package_id>.yaml`**:
   - Header: `# yaml-language-server: $schema=https://aka.ms/winget-manifest.version.1.6.0.schema.json`
   - Fields: `PackageIdentifier`, `PackageVersion`, `DefaultLocale: en-US`, `ManifestType: version`, `ManifestVersion: 1.6.0`
2. **`<package_id>.locale.en-US.yaml`**:
   - Header: `# yaml-language-server: $schema=https://aka.ms/winget-manifest.defaultLocale.1.6.0.schema.json`
   - Fields:
     - `PackageIdentifier`
     - `PackageVersion`
     - `PackageLocale: en-US`
     - `Publisher: <owner>`
     - `PackageName: KFX Converter`
     - `License: MIT`
     - `ShortDescription: High-performance native EPUB to Amazon KFX converter written in Rust`
     - `PackageUrl: https://github.com/<repo>`
     - `Tags:` (`epub`, `kfx`, `kindle`, `ebook`, `converter`, `word-wise`)
     - `ManifestType: defaultLocale`
     - `ManifestVersion: 1.6.0`
3. **`<package_id>.installer.yaml`**:
   - Header: `# yaml-language-server: $schema=https://aka.ms/winget-manifest.installer.1.6.0.schema.json`
   - Fields:
     - `PackageIdentifier`
     - `PackageVersion`
     - `InstallerType: zip`
     - `NestedInstallerType: portable`
     - `NestedInstallerFiles:` (single-quoted Windows paths to avoid YAML backslash escape errors):
       - `RelativeFilePath: 'kfx-converter-x86_64-pc-windows-msvc\kfx-conv.exe'`, `PortableCommandAlias: kfx-conv`
       - `RelativeFilePath: 'kfx-converter-x86_64-pc-windows-msvc\kfx-studio.exe'`, `PortableCommandAlias: kfx-studio`
     - `Installers:`
       - `Architecture: x64`
       - `InstallerUrl: https://github.com/<repo>/releases/download/v<version>/kfx-converter-x86_64-pc-windows-msvc.zip`
       - `InstallerSha256: <UPPERCASE-64-HEX-SHA256>`
     - `ManifestType: installer`
     - `ManifestVersion: 1.6.0`

### 4.7 Built-in `--validate` Checks

Executed automatically after writing all files when `--validate` is passed:
1. **Homebrew Ruby (`kfx-converter.rb`):**
   - Balanced `class`/`def`/`on_macos`/`on_linux`/`on_arm`/`on_intel`/`test do` vs. `end` block counts and balanced double-quoted strings.
   - Required tokens present (`class KfxConverter < Formula`, `license "MIT"`, `bin.install "kfx-conv"`, `shell_output("#{bin}/kfx-conv --version")`, version string, lowercase 64-hex `sha256` values).
   - If `ruby` is available on `PATH` (`shutil.which("ruby")`), run `ruby -c <formula_path>` with `subprocess.run(..., check=False, capture_output=True, text=True)` and fail on non-zero return code.
2. **Scoop JSON (`kfx-converter.json`):**
   - Parses cleanly with `json.loads`.
   - Required keys present: `version`, `description`, `homepage`, `license`, `architecture.64bit.{url,hash,extract_dir}`, `bin`, `shortcuts`, `checkver`, `autoupdate.{architecture.64bit.url,hash.url}`.
   - `architecture.64bit.hash` matches `^[0-9a-f]{64}$` (lowercase).
3. **WinGet YAML (`*.yaml`):**
   - First line of each file matches exact `# yaml-language-server: $schema=https://aka.ms/winget-manifest.<type>.1.6.0.schema.json` header (`version`, `defaultLocale`, `installer`).
   - Required keys present per manifest type, `PackageVersion` equals `--version`, `ManifestVersion` equals `1.6.0`.
   - `InstallerSha256` matches `^[0-9A-F]{64}$` (**strictly uppercase**).
   - `NestedInstallerFiles` contains both `'kfx-converter-x86_64-pc-windows-msvc\kfx-conv.exe'` (`kfx-conv`) and `'kfx-converter-x86_64-pc-windows-msvc\kfx-studio.exe'` (`kfx-studio`).
   - If `yaml` (PyYAML) is importable, opportunistically verify strict YAML parsing via `yaml.safe_load` without making PyYAML a hard dependency.

---

## 5. Deliverable 2: `tests/test_package_manifests.py`

Pure Python `unittest` test suite (stdlib only; optional `ruby -c` and PyYAML assertions skipped cleanly if unavailable). All filesystem artifacts created inside `tempfile.TemporaryDirectory()`. Zero sleeps.

### Required Test Cases
1. **3-target generation & parity:** Generates manifests from synthetic checksums for `aarch64-apple-darwin`, `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc` with `--validate`; asserts exact URLs, versions, and SHA-256 parity across Homebrew (lowercase), Scoop (lowercase), and WinGet (uppercase).
2. **Optional targets:** Adds `x86_64-apple-darwin` and `aarch64-unknown-linux-gnu`; verifies Homebrew emits `on_macos { on_intel }` and `on_linux { on_arm }` blocks with exact hashes, and omits them when absent.
3. **WinGet schema & paths:** Verifies directory layout `winget/manifests/h/hwanjongyu/KfxConverter/<ver>/`, schema header lines, `ManifestType` (`version`, `defaultLocale`, `installer`), `ManifestVersion: 1.6.0`, `PackageVersion`, uppercase `InstallerSha256`, and `NestedInstallerFiles` paths & aliases.
4. **Custom `--repo` derivation:** Verifies identifier and directory derivation for a different `owner/repo` (e.g., `acme-org/my_tool` -> `a/acme-org/MyTool/<ver>/`).
5. **Checksum binary indicator (` *`) and CRLF tolerance:** Verifies `<hash> *<file>\r\n` parses identically to `<hash>  <file>\n`.
6. **Negative / error cases:**
   - Missing required target checksum -> non-zero exit.
   - Invalid `--version` (including leading `v0.1.4`, `0.1`, empty string, shell metacharacters) -> non-zero exit.
   - Corrupted SHA-256 (wrong length, non-hex char) -> non-zero exit.
   - Duplicate filename entry in `checksums.txt` -> non-zero exit.
   - Path traversal filename (`../evil.tar.gz`, `dir/file.tar.gz`, `dir\file.zip`, leading `-flag`) -> non-zero exit.
   - Invalid `--repo` (missing `/`, extra `/`, `..`) -> non-zero exit.
7. **Workflow cross-check:** Parses `.github/workflows/release.yml` (pure Python regex/text scan of the `build.strategy.matrix.include` block, or PyYAML if installed) and asserts every CI build target and `archive_ext` matches the generator's `REQUIRED_TARGETS` mapping.
8. **Built-in validator negative tests:** Mutating a generated WinGet `InstallerSha256` to lowercase or corrupting Ruby syntax fails validation.

---

## 6. Deliverable 3: `.github/workflows/release.yml`

Only the 4 pinned Action SHAs from Section 1 may be used. Top-level `permissions: contents: read` remains unchanged.

### 6.1 New Job: `package-manifests`
- `name: Generate & Validate Package Manifests`
- `needs: build`
- Runs on **both** tag pushes and `workflow_dispatch` (no tag-only `if:`).
- `runs-on: ubuntu-24.04`
- `timeout-minutes: 10`
- `permissions: { contents: read }`
- Steps:
  1. Checkout repository (`actions/checkout@11d5960a326750d5838078e36cf38b85af677262`, `persist-credentials: false`).
  2. Download build artifacts (`actions/download-artifact@d3f86a106a0bac45b974a628896c90dbdf5c8093`, `pattern: release-*`, `path: artifacts`, `merge-multiple: true`).
  3. Combine & verify `checksums.txt` inside `artifacts/` (preserving exact normalization: `tr -d '\r'`, `LC_ALL=C sort -k2`, no `\r`, `sha256sum -c checksums.txt`). Do **not** delete archives yet if re-checking; copy `artifacts/checksums.txt` to a staging path for artifact upload.
  4. Resolve version via `env:` (`REF_NAME: ${{ github.ref_name }}`, `FULL_REF: ${{ github.ref }}`) into `$GITHUB_OUTPUT`:
     - If `FULL_REF` starts with `refs/tags/v`: strip leading `v` from `REF_NAME`.
     - Else (`workflow_dispatch`): read `data["package"]["version"]` from `Cargo.toml` with `python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml","rb"))["package"]["version"])'`.
  5. Run generator + validation via `env:` (`PKG_VERSION: ${{ steps.version.outputs.version }}`, `REPO_SLUG: ${{ github.repository }}`):
     - `python3 scripts/generate_package_manifests.py --version "$PKG_VERSION" --repo "$REPO_SLUG" --checksums artifacts/checksums.txt --out-dir dist/package-manifests --validate`
     - Verify Ruby syntax explicitly if `ruby` is available (`ruby -c dist/package-manifests/homebrew/Formula/kfx-converter.rb`).
  6. Pack tarball: `tar -czf dist/kfx-converter-package-manifests.tar.gz -C dist/package-manifests .`
  7. Upload 3 short-lived artifacts (`actions/upload-artifact@ea165f8d65b6e75b540449e92b4886f43607fa02`, `retention-days: 7`):
     - `package-manifests` (`dist/package-manifests/`)
     - `release-checksums` (`artifacts/checksums.txt`)
     - `package-manifests-archive` (`dist/kfx-converter-package-manifests.tar.gz`)

### 6.2 Updated Job: `release`
- Change `needs: build` -> `needs: package-manifests`.
- Keep `if: startsWith(github.ref, 'refs/tags/v')`, `timeout-minutes: 10`, `permissions: { contents: write }`.
- Download:
  - `pattern: release-*` into `artifacts/` (`merge-multiple: true`), then `rm -f artifacts/*.sha256`.
  - `name: release-checksums` into `artifacts/`.
  - `name: package-manifests-archive` into `artifacts/`.
- Run `(cd artifacts && sha256sum -c checksums.txt)` to verify the exact archives being released match the hashes baked into the generated manifests.
- Publish `artifacts/*` via `softprops/action-gh-release@3bb12739c298aeb8a4eeaf626c5b8d85266b0e65` (`generate_release_notes: true`).

### 6.3 New Optional-Secret-Gated Publish Jobs

All three jobs share:
- `needs: release`
- `if: startsWith(github.ref, 'refs/tags/v')`
- `runs-on: ubuntu-24.04`
- `timeout-minutes: 10`
- `permissions: { contents: read }`

#### `publish-homebrew`
- Inputs via `env:`:
  - `TAP_TOKEN: ${{ secrets.HOMEBREW_TAP_TOKEN }}`
  - `TAP_REPO: ${{ vars.HOMEBREW_TAP_REPO || 'hwanjongyu/homebrew-tap' }}`
  - `REF_NAME: ${{ github.ref_name }}`
- If `[ -z "${TAP_TOKEN:-}" ]`: emit `::notice::HOMEBREW_TAP_TOKEN not configured; skipping Homebrew tap update.` and `exit 0`.
- Validate `TAP_REPO` against `^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$` (no `..`).
- Download `package-manifests` artifact into `manifests/`.
- Clone `https://github.com/${TAP_REPO}.git` using a temp `GIT_ASKPASS` script (Section 6.4), copy `manifests/homebrew/Formula/kfx-converter.rb` to `tap/Formula/kfx-converter.rb`, commit only if `git diff --cached --quiet` reports changes, and push to default branch.

#### `publish-scoop`
- Inputs via `env:`:
  - `BUCKET_TOKEN: ${{ secrets.SCOOP_BUCKET_TOKEN }}`
  - `BUCKET_REPO: ${{ vars.SCOOP_BUCKET_REPO || 'hwanjongyu/scoop-bucket' }}`
  - `REF_NAME: ${{ github.ref_name }}`
- If `[ -z "${BUCKET_TOKEN:-}" ]`: emit `::notice::SCOOP_BUCKET_TOKEN not configured; skipping Scoop bucket update.` and `exit 0`.
- Validate `BUCKET_REPO` against `^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$` (no `..`).
- Download `package-manifests` artifact into `manifests/`.
- Clone `https://github.com/${BUCKET_REPO}.git` using temp `GIT_ASKPASS`, copy `manifests/scoop/bucket/kfx-converter.json` to `bucket/bucket/kfx-converter.json`, commit only if changed, and push to default branch.

#### `publish-winget`
- Inputs via `env:`:
  - `GH_TOKEN: ${{ secrets.WINGET_TOKEN }}`
  - `REF_NAME: ${{ github.ref_name }}`
  - `REPO_SLUG: ${{ github.repository }}`
- If `[ -z "${GH_TOKEN:-}" ]`: emit `::notice::WINGET_TOKEN not configured; skipping WinGet PR submission.` and `exit 0`.
- Download `package-manifests` artifact into `manifests/`.
- Derive `VERSION="${REF_NAME#v}"` and `BRANCH="kfx-converter-${VERSION}"`.
- Determine fork owner via `gh api user --jq .login`, ensure fork of `microsoft/winget-pkgs` exists (`gh repo fork microsoft/winget-pkgs --clone=false || true`), sync fork (`gh repo sync "<fork_owner>/winget-pkgs" --force`), check whether an open PR already exists for `--head "<fork_owner>:${BRANCH}"` against `microsoft/winget-pkgs` (if yes, log `::notice::` and `exit 0` for idempotency).
- Shallow-clone fork using temp `GIT_ASKPASS` reading `GH_TOKEN`, create/reset branch `"$BRANCH"`, copy `manifests/winget/manifests/*` into `manifests/`, commit if changed, push branch, and open PR with `gh pr create --repo microsoft/winget-pkgs --head "<fork_owner>:${BRANCH}" --base master --title "New version: <pkg_id> version ${VERSION}" --body ...`.

### 6.4 Workflow Security Checklist (Mandatory)

- [ ] **No direct `${{ ... }}` interpolation in any `run:` block** — all secrets, vars, refs, outputs, and repository names pass strictly via `env:`.
- [ ] **No tokens in remote URLs, `.git/config`, command-line arguments, or logs.**
- [ ] **Ephemeral `GIT_ASKPASS` helper:** created with `mktemp`, `chmod 700`, cleaned up via `trap 'rm -f "$ASKPASS"' EXIT`, and reads the token from an environment variable rather than embedding the secret value on disk:
  ```bash
  ASKPASS="$(mktemp)"
  trap 'rm -f "$ASKPASS"' EXIT
  chmod 700 "$ASKPASS"
  cat <<'EOF' > "$ASKPASS"
  #!/usr/bin/env bash
  case "$1" in
    *Username*) printf '%s\n' "x-access-token" ;;
    *Password*) printf '%s\n' "${GIT_PUSH_TOKEN}" ;;
  esac
  EOF
  export GIT_ASKPASS="$ASKPASS" GIT_TERMINAL_PROMPT=0 GIT_PUSH_TOKEN="$TOKEN"
  ```
- [ ] **All shell variables double-quoted**, `set -euo pipefail` in every bash step.
- [ ] **Pinned Action SHAs only** — zero unpinned tags (`@v4`, `@main`) and zero new third-party actions.
- [ ] **Least privilege:** `permissions: { contents: read }` on `package-manifests` and all three `publish-*` jobs; `contents: write` restricted solely to `release`.
- [ ] **`persist-credentials: false`** on every `actions/checkout` step.
- [ ] **Repo slug validation** before cloning `TAP_REPO` / `BUCKET_REPO`.

---

## 7. Deliverable 4: `.github/workflows/ci.yml`

In the existing `lint-and-format` job (`.github/workflows/ci.yml` L27–53, `ubuntu-24.04`), append a fast step after `cargo clippy`:

```yaml
      - name: Test package manifest generator
        run: python3 -m unittest discover -s tests -p "test_package_manifests.py" -v
```

Notes:
- Runs on every push, PR, and `workflow_dispatch` (already skipped on `schedule` by L29).
- Requires no Rust build artifacts and no pip installs; executes in under 1 second.

---

## 8. Deliverable 5: Documentation Updates

1. **`packaging/README.md` (new):**
   - Pipeline overview diagram/summary (`build` -> `package-manifests` -> `release` -> secret-gated `publish-*`).
   - One-time maintainer setup for:
     - `hwanjongyu/homebrew-tap` (required layout `Formula/kfx-converter.rb`, fine-grained PAT scope `Contents: Read and write` -> secret `HOMEBREW_TAP_TOKEN`, optional var `HOMEBREW_TAP_REPO`).
     - `hwanjongyu/scoop-bucket` (required layout `bucket/kfx-converter.json`, fine-grained PAT scope `Contents: Read and write` -> secret `SCOOP_BUCKET_TOKEN`, optional var `SCOOP_BUCKET_REPO`).
     - WinGet (`microsoft/winget-pkgs` fork, PAT scope -> secret `WINGET_TOKEN`; note public PR review SLA and `wingetvalidate` / WinGet Bot checks).
   - Local generation, `--validate`, and unit test commands.
   - Note on `kfx-studio` Homebrew Cask being deferred until macOS app signing/notarization.
2. **`README.md` (edit):**
   - Under `## 📦 Project Structure` (L76–166), add `scripts/` (`generate_package_manifests.py`), `packaging/` (`README.md`), and `tests/` (`test_package_manifests.py`).
   - Under `## 🚀 Installation & Building` (L170–211), add `### Package Managers (Recommended)` right before `### Prerequisites` covering Homebrew (`brew tap hwanjongyu/tap && brew install kfx-converter`), Scoop (`scoop bucket add kfx https://github.com/hwanjongyu/scoop-bucket && scoop install kfx-converter`), WinGet (`winget install hwanjongyu.KfxConverter`), and prebuilt GitHub Releases archives.
3. **`docs/CLI_GUIDE.md` (edit):**
   - Add a concise `## Installation` quick-reference section (or pre-Synopsis block) listing Homebrew, Scoop, WinGet, and GitHub Releases commands for `kfx-conv`.

---

## 9. Acceptance Criteria & Verification Plan

| # | Criterion | Verification Method |
| :-: | :--- | :--- |
| 1 | `scripts/generate_package_manifests.py` uses Python 3 stdlib only and handles all CLI flags & errors per Section 4 | Static inspection + unit tests |
| 2 | Generated Homebrew, Scoop, and WinGet manifests match Section 4.4–4.6 exactly (including lowercase vs. uppercase SHA-256) | `python3 -m unittest discover -s tests -p "test_package_manifests.py" -v` |
| 3 | Ruby syntax passes `ruby -c` on generated `kfx-converter.rb` | `--validate` + explicit `ruby -c` check |
| 4 | Target triples & archive extensions stay synchronized with `.github/workflows/release.yml` | Cross-check unit test |
| 5 | `release.yml` and `ci.yml` parse as valid YAML, reuse only the 4 pinned SHAs, and pass the Section 6.4 security checklist | `python3 -c "import yaml; ..."` + diff audit |
| 6 | Publish jobs skip gracefully (exit 0 + `::notice::`) when secrets are unset and never leak tokens | Shell review of `publish-*` steps |
| 7 | `packaging/README.md`, `README.md`, and `docs/CLI_GUIDE.md` are updated consistently with actual commands and paths | Doc diff review |
| 8 | Existing Rust crate files (`src/`, `Cargo.toml`, `Cargo.lock`) remain untouched | `git status` / `git diff --stat` |

---

## 10. Optional Follow-Up Notes (Not in Stage 1 Scope)

- **`Cargo.toml` license field:** Adding `license = "MIT"` to `[package]` in `Cargo.toml` aligns crate metadata with `LICENSE` and `README.md` (currently omitted). Deferred to avoid touching Cargo metadata in Stage 1.
- **macOS Cask / Windows Installer:** Future Stage 2 work can add macOS `.app` bundling, code signing/notarization, and a Homebrew Cask for `kfx-studio`.
- **WinGet PR automation refinement:** If `microsoft/winget-pkgs` submission requires custom release notes URLs or `wingetcreate` validation, those can be added after the first live release PR.
