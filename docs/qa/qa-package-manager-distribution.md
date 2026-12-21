# QA Report: Stage 1 — Package Manager Distribution Automation

- **Date (UTC):** `2026-12-21T15:20:44Z`
- **Specification:** [`docs/specs/spec-package-manager-distribution.md`](../specs/spec-package-manager-distribution.md)
- **Overall Verdict:** **PASS**
- **Environment:**
  - Python `3.12.3`
  - Ruby `4.0.10 (2026-11-19 revision a704b7cd95) +PRISM [x86_64-linux]`
  - PyYAML `6.0.1`
  - `actionlint`: **unavailable** (not installed in host environment)
- **Hygiene Guarantee:** No production code, scripts, workflows, or tests were modified. All CLI smoke tests ran inside `mktemp -d` directories cleaned up via `trap 'rm -rf "$TMP"' EXIT`. All Python runs used `PYTHONDONTWRITEBYTECODE=1`. No `git commit` or `git push` executed.

---

## 1. Summary Matrix

| # | Check | Command / Method | Exit Code | Verdict |
| :-: | :--- | :--- | :-: | :-: |
| 1 | Unit/integration test suite | `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_package_manifests.py" -v` | `0` | **PASS** (15/15) |
| 2a | E2E CLI smoke test (3 required targets) + `--validate` + `ruby -c` | `generate_package_manifests.py --version 0.1.4 ... --validate` + `ruby -c` | `0` | **PASS** |
| 2b | Scoop JSON & `autoupdate.hash.find` regex match | Python `json.loads` + `re.search` against realistic `checksums.txt` | `0` | **PASS** |
| 2c | WinGet v1.6.0 YAML verification (PyYAML) | `yaml.safe_load`, schema headers, uppercase SHA-256, `NestedInstallerFiles`, `PortableCommandAlias` | `0` | **PASS** |
| 2d | E2E CLI smoke test (5 targets incl. optional) + `ruby -c` | `on_macos` (`on_arm`+`on_intel`) & `on_linux` (`on_intel`+`on_arm`) | `0` | **PASS** |
| 2e | `tomllib` version resolution snippet (`Cargo.toml`) | `python3 -c 'import tomllib; ...'` + `release.yml` version step dry-run | `0` | **PASS** |
| 2f | Extra checks: stdlib-only (PyYAML blocked), non-UTF-8/missing file, determinism | `sys.modules["yaml"] = None`, bad inputs, `diff -ru` | `0` | **PASS** |
| 3a | Workflow YAML parsing (`release.yml`, `ci.yml`) | `yaml.safe_load` | `0` | **PASS** |
| 3b | Action SHA pinning (`release.yml`, `ci.yml`) | All 46 `uses:` entries checked (`./...` or 40-char hex SHA) | `0` | **PASS** (0 unpinned) |
| 3c | `${{ ... }}` inside `run:` blocks | Regex scan of every step's `run:` in `release.yml` and `ci.yml` | `0` | **PASS*** (6 pre-existing in untouched `build` job; 0 in new/modified jobs & `ci.yml`) |
| 3d | `bash -n` syntax check on `release.yml` | All 15 `shell: bash` `run:` blocks | `0` | **PASS** (15/15) |
| 3e | Artifact download glob (`release-*-*-*`) | `fnmatch.fnmatchcase` against build uploads & `package-manifests` uploads | `0` | **PASS** |
| 3f | Secret-gate & repo-slug dry-runs | Bash execution of `publish-{homebrew,scoop,winget}` gate steps & `TAP_REPO` validation | `0` | **PASS** |
| 3g | `actionlint` | `command -v actionlint` | N/A | **N/A** (unavailable) |
| 4a | Rust formatting | `cargo fmt -- --check` | `0` | **PASS** |
| 4b | Rust library tests (`--no-default-features`) | `cargo test --lib --no-default-features` | `0` | **PASS** (445 passed, 0 failed) |
| 5 | Working tree & scope audit | `git status --short`, `git diff --stat`, `git diff --name-only` | `0` | **PASS** |
| 6 | AC #7: Documentation link & command consistency | `README.md`, `docs/CLI_GUIDE.md`, `packaging/README.md` refs & relative link resolution | `0` | **PASS** |
| R2-1 | Round 2 unit/integration test suite | `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_package_manifests.py" -v` | `0` | **PASS** (15/15) |
| R2-2 | Bare-repo shallow-clone `--force-with-lease` simulation | Exact `EXPECTED_OID` + `git push --force-with-lease` from `publish-winget` (new branch, update, stale reject) | `0` | **PASS** |
| R2-3 | Round 2 `release.yml` YAML, `bash -n`, SHA pinning, interpolation | `yaml.safe_load`, 26 `uses:`, 15 `bash -n`, 0 `${{ ... }}` in new/modified jobs | `0` | **PASS** |
| R2-4 | Symmetric `REPO_SLUG`/`VERSION` regex checks & `formula_path.resolve()` | 14/14 cases each for `publish-{homebrew,scoop,winget}` + relative `--out-dir` with `--validate` | `0` | **PASS** |
| R2-5 | `.gitignore` & clean working tree audit | `git check-ignore -v scripts/__pycache__/foo.pyc`, `git status --short --untracked-files=all` | `0` | **PASS** |

---

## 2. Detailed Verification Evidence

### 2.1 Tool Versions & Unit/Integration Test Suite

**Command:**
```bash
python3 --version && (ruby --version || echo "ruby: unavailable") && (python3 -c "import yaml; print('PyYAML', yaml.__version__)" || echo "PyYAML: unavailable") && (command -v actionlint && actionlint --version || echo "actionlint: unavailable") && PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_package_manifests.py" -v
```
**Exit code:** `0`

```text
Python 3.12.3
ruby 4.0.10 (2026-11-19 revision a704b7cd95) +PRISM [x86_64-linux]
PyYAML 6.0.1
actionlint: unavailable
test_binary_indicator_crlf_and_extra_files (test_package_manifests.TestPackageManifestGenerator.test_binary_indicator_crlf_and_extra_files) ... ok
test_corrupted_sha256_fails (test_package_manifests.TestPackageManifestGenerator.test_corrupted_sha256_fails) ... ok
test_custom_repo_winget_derivation (test_package_manifests.TestPackageManifestGenerator.test_custom_repo_winget_derivation) ... ok
test_duplicate_filename_fails (test_package_manifests.TestPackageManifestGenerator.test_duplicate_filename_fails) ... ok
test_generated_formula_passes_ruby_c (test_package_manifests.TestPackageManifestGenerator.test_generated_formula_passes_ruby_c) ... ok
test_generated_winget_yaml_parses_with_pyyaml_if_available (test_package_manifests.TestPackageManifestGenerator.test_generated_winget_yaml_parses_with_pyyaml_if_available) ... ok
test_invalid_repo_fails (test_package_manifests.TestPackageManifestGenerator.test_invalid_repo_fails) ... ok
test_invalid_versions_fail (test_package_manifests.TestPackageManifestGenerator.test_invalid_versions_fail) ... ok
test_missing_required_target_fails (test_package_manifests.TestPackageManifestGenerator.test_missing_required_target_fails) ... ok
test_optional_targets_emitted_when_present (test_package_manifests.TestPackageManifestGenerator.test_optional_targets_emitted_when_present) ... ok
test_release_workflow_matrix_matches_required_targets (test_package_manifests.TestPackageManifestGenerator.test_release_workflow_matrix_matches_required_targets) ... ok
test_three_target_generation_and_hash_parity (test_package_manifests.TestPackageManifestGenerator.test_three_target_generation_and_hash_parity) ... ok
test_unsafe_filenames_fail (test_package_manifests.TestPackageManifestGenerator.test_unsafe_filenames_fail) ... ok
test_validator_rejects_lowercase_winget_sha_and_bad_ruby (test_package_manifests.TestPackageManifestGenerator.test_validator_rejects_lowercase_winget_sha_and_bad_ruby) ... ok
test_winget_schema_headers_and_nested_installers (test_package_manifests.TestPackageManifestGenerator.test_winget_schema_headers_and_nested_installers) ... ok

----------------------------------------------------------------------
Ran 15 tests in 6.020s

OK
```

---

### 2.2 End-to-End CLI Smoke Tests & Generated Artifacts

Executed inside a temporary directory (`TMP="$(mktemp -d)"`, cleaned up on `EXIT` trap).

**Checksums input (Smoke Test 1 — 3 required targets):**
```text
1111111111111111111111111111111111111111111111111111111111111111  kfx-converter-aarch64-apple-darwin.tar.gz
2222222222222222222222222222222222222222222222222222222222222222  kfx-converter-x86_64-unknown-linux-gnu.tar.gz
aabbccddeeff00112233445566778899aabbccddeeff00112233445566778899  kfx-converter-x86_64-pc-windows-msvc.zip
```

**Exit code:** `0`

```text
=== CLI Smoke Test 1 (3 required targets) ===
wrote /tmp/tmp.exXVtT5iUc/out/homebrew/Formula/kfx-converter.rb
wrote /tmp/tmp.exXVtT5iUc/out/scoop/bucket/kfx-converter.json
wrote /tmp/tmp.exXVtT5iUc/out/winget/manifests/h/hwanjongyu/KfxConverter/0.1.4/hwanjongyu.KfxConverter.yaml
wrote /tmp/tmp.exXVtT5iUc/out/winget/manifests/h/hwanjongyu/KfxConverter/0.1.4/hwanjongyu.KfxConverter.locale.en-US.yaml
wrote /tmp/tmp.exXVtT5iUc/out/winget/manifests/h/hwanjongyu/KfxConverter/0.1.4/hwanjongyu.KfxConverter.installer.yaml
=== ruby -c (3 required targets) ===
Syntax OK
=== Scoop JSON + autoupdate.hash.find regex check ===
find regex: '([0-9a-fA-F]{64})\\s+kfx-converter-x86_64-pc-windows-msvc\\.zip'
text-mode match group(1): aabbccddeeff00112233445566778899aabbccddeeff00112233445566778899
binary-mode (' *') match: False
Scoop JSON checks: OK
=== WinGet YAML PyYAML checks ===
hwanjongyu.KfxConverter.yaml: header OK, ManifestType=version, ManifestVersion=1.6.0, PackageVersion=0.1.4
hwanjongyu.KfxConverter.locale.en-US.yaml: header OK, ManifestType=defaultLocale, ManifestVersion=1.6.0, PackageVersion=0.1.4
hwanjongyu.KfxConverter.installer.yaml: header OK, ManifestType=installer, ManifestVersion=1.6.0, PackageVersion=0.1.4
  InstallerSha256: AABBCCDDEEFF00112233445566778899AABBCCDDEEFF00112233445566778899 (uppercase 64-hex OK)
  NestedInstallerFiles: [('kfx-converter-x86_64-pc-windows-msvc\\kfx-conv.exe', 'kfx-conv'), ('kfx-converter-x86_64-pc-windows-msvc\\kfx-studio.exe', 'kfx-studio')]
WinGet YAML checks: OK
```

#### Generated Outputs (Smoke Test 1 — 3 Required Targets)

**`homebrew/Formula/kfx-converter.rb`:**
```ruby
class KfxConverter < Formula
  desc "High-performance native EPUB to Amazon KFX converter written in Rust"
  homepage "https://github.com/hwanjongyu/kfx_converter"
  version "0.1.4"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/hwanjongyu/kfx_converter/releases/download/v0.1.4/kfx-converter-aarch64-apple-darwin.tar.gz"
      sha256 "1111111111111111111111111111111111111111111111111111111111111111"
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/hwanjongyu/kfx_converter/releases/download/v0.1.4/kfx-converter-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "2222222222222222222222222222222222222222222222222222222222222222"
    end
  end

  def install
    bin.install "kfx-conv"
    doc.install "README.md" if File.exist?("README.md")
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/kfx-conv --version")
  end
end
```

**`scoop/bucket/kfx-converter.json`:**
```json
{
  "version": "0.1.4",
  "description": "High-performance native EPUB to Amazon KFX converter written in Rust",
  "homepage": "https://github.com/hwanjongyu/kfx_converter",
  "license": "MIT",
  "architecture": {
    "64bit": {
      "url": "https://github.com/hwanjongyu/kfx_converter/releases/download/v0.1.4/kfx-converter-x86_64-pc-windows-msvc.zip",
      "hash": "aabbccddeeff00112233445566778899aabbccddeeff00112233445566778899",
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
        "url": "https://github.com/hwanjongyu/kfx_converter/releases/download/v$version/kfx-converter-x86_64-pc-windows-msvc.zip"
      }
    },
    "hash": {
      "url": "$baseurl/checksums.txt",
      "find": "([0-9a-fA-F]{64})\\s+kfx-converter-x86_64-pc-windows-msvc\\.zip"
    }
  }
}
```

**`winget/manifests/h/hwanjongyu/KfxConverter/0.1.4/hwanjongyu.KfxConverter.yaml`:**
```yaml
# yaml-language-server: $schema=https://aka.ms/winget-manifest.version.1.6.0.schema.json
PackageIdentifier: hwanjongyu.KfxConverter
PackageVersion: 0.1.4
DefaultLocale: en-US
ManifestType: version
ManifestVersion: 1.6.0
```

**`winget/manifests/h/hwanjongyu/KfxConverter/0.1.4/hwanjongyu.KfxConverter.locale.en-US.yaml`:**
```yaml
# yaml-language-server: $schema=https://aka.ms/winget-manifest.defaultLocale.1.6.0.schema.json
PackageIdentifier: hwanjongyu.KfxConverter
PackageVersion: 0.1.4
PackageLocale: en-US
Publisher: hwanjongyu
PackageName: KFX Converter
License: MIT
ShortDescription: High-performance native EPUB to Amazon KFX converter written in Rust
PackageUrl: https://github.com/hwanjongyu/kfx_converter
Tags:
  - epub
  - kfx
  - kindle
  - ebook
  - converter
  - word-wise
ManifestType: defaultLocale
ManifestVersion: 1.6.0
```

**`winget/manifests/h/hwanjongyu/KfxConverter/0.1.4/hwanjongyu.KfxConverter.installer.yaml`:**
```yaml
# yaml-language-server: $schema=https://aka.ms/winget-manifest.installer.1.6.0.schema.json
PackageIdentifier: hwanjongyu.KfxConverter
PackageVersion: 0.1.4
InstallerType: zip
NestedInstallerType: portable
NestedInstallerFiles:
  - RelativeFilePath: 'kfx-converter-x86_64-pc-windows-msvc\kfx-conv.exe'
    PortableCommandAlias: kfx-conv
  - RelativeFilePath: 'kfx-converter-x86_64-pc-windows-msvc\kfx-studio.exe'
    PortableCommandAlias: kfx-studio
Installers:
  - Architecture: x64
    InstallerUrl: https://github.com/hwanjongyu/kfx_converter/releases/download/v0.1.4/kfx-converter-x86_64-pc-windows-msvc.zip
    InstallerSha256: AABBCCDDEEFF00112233445566778899AABBCCDDEEFF00112233445566778899
ManifestType: installer
ManifestVersion: 1.6.0
```

#### Smoke Test 2 (Optional Targets Included) & `tomllib` Version Snippet

```text
=== CLI Smoke Test 2 (with optional targets) ===
wrote /tmp/tmp.exXVtT5iUc/out_opt/homebrew/Formula/kfx-converter.rb
wrote /tmp/tmp.exXVtT5iUc/out_opt/scoop/bucket/kfx-converter.json
wrote /tmp/tmp.exXVtT5iUc/out_opt/winget/manifests/h/hwanjongyu/KfxConverter/0.1.4/hwanjongyu.KfxConverter.yaml
wrote /tmp/tmp.exXVtT5iUc/out_opt/winget/manifests/h/hwanjongyu/KfxConverter/0.1.4/hwanjongyu.KfxConverter.locale.en-US.yaml
wrote /tmp/tmp.exXVtT5iUc/out_opt/winget/manifests/h/hwanjongyu/KfxConverter/0.1.4/hwanjongyu.KfxConverter.installer.yaml
Syntax OK
Optional targets check: on_macos has on_arm + on_intel; on_linux has on_intel + on_arm: OK
```

**`homebrew/Formula/kfx-converter.rb` (with optional targets):**
```ruby
class KfxConverter < Formula
  desc "High-performance native EPUB to Amazon KFX converter written in Rust"
  homepage "https://github.com/hwanjongyu/kfx_converter"
  version "0.1.4"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/hwanjongyu/kfx_converter/releases/download/v0.1.4/kfx-converter-aarch64-apple-darwin.tar.gz"
      sha256 "1111111111111111111111111111111111111111111111111111111111111111"
    end
    on_intel do
      url "https://github.com/hwanjongyu/kfx_converter/releases/download/v0.1.4/kfx-converter-x86_64-apple-darwin.tar.gz"
      sha256 "3333333333333333333333333333333333333333333333333333333333333333"
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/hwanjongyu/kfx_converter/releases/download/v0.1.4/kfx-converter-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "2222222222222222222222222222222222222222222222222222222222222222"
    end
    on_arm do
      url "https://github.com/hwanjongyu/kfx_converter/releases/download/v0.1.4/kfx-converter-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "4444444444444444444444444444444444444444444444444444444444444444"
    end
  end

  def install
    bin.install "kfx-conv"
    doc.install "README.md" if File.exist?("README.md")
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/kfx-conv --version")
  end
end
```

**`tomllib` version resolution snippet:**
```bash
python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["package"]["version"])'
# output: 0.1.4
```

#### Extra Determinism, Fallback & Edge-Case Checks

**Exit code:** `0`

```text
=== Pure-stdlib fallback (PyYAML blocked) ===
wrote /tmp/tmp.R2m8Xt60n9/out_noyaml/homebrew/Formula/kfx-converter.rb
wrote /tmp/tmp.R2m8Xt60n9/out_noyaml/scoop/bucket/kfx-converter.json
wrote /tmp/tmp.R2m8Xt60n9/out_noyaml/winget/manifests/h/hwanjongyu/KfxConverter/0.1.4/hwanjongyu.KfxConverter.yaml
wrote /tmp/tmp.R2m8Xt60n9/out_noyaml/winget/manifests/h/hwanjongyu/KfxConverter/0.1.4/hwanjongyu.KfxConverter.locale.en-US.yaml
wrote /tmp/tmp.R2m8Xt60n9/out_noyaml/winget/manifests/h/hwanjongyu/KfxConverter/0.1.4/hwanjongyu.KfxConverter.installer.yaml
Stdlib-only execution (--validate without PyYAML): OK
=== Non-UTF-8 & missing checksums file ===
non-UTF-8 rc=1: error: Checksums file /tmp/tmp.R2m8Xt60n9/bad_utf8.txt is not valid UTF-8: 'utf-8' codec can't decode byte 0xff in position 0: invalid start byte
missing file rc=1: error: Checksums file does not exist or is not a file: /tmp/tmp.R2m8Xt60n9/does_not_exist.txt
=== Deterministic byte-for-byte re-generation ===
Determinism diff: identical (OK)
=== Version resolution step (tag vs dispatch) ===
  refs/tags/v0.1.4 (v0.1.4) -> version=0.1.4
  refs/tags/v1.2.3-rc.1 (v1.2.3-rc.1) -> version=1.2.3-rc.1
  refs/heads/main (main) -> version=0.1.4
```

Static AST import audit confirmed LF line endings (`CRLF=False`) and stdlib-only imports (apart from opportunistic `yaml` inside `try/except ImportError`):
```text
scripts/generate_package_manifests.py: CRLF=False, imports=['__future__', 'argparse', 'json', 'pathlib', 're', 'shutil', 'subprocess', 'sys', 'typing', 'yaml'], non_stdlib=['yaml']
tests/test_package_manifests.py: CRLF=False, imports=['__future__', 'importlib', 'json', 'pathlib', 're', 'shutil', 'subprocess', 'sys', 'tempfile', 'unittest', 'yaml'], non_stdlib=['yaml']
-rw-r--r-- 1 drew drew  5819 Dec 21 10:18 packaging/README.md
-rwxr-xr-x 1 drew drew 27980 Dec 21 10:18 scripts/generate_package_manifests.py
-rw-r--r-- 1 drew drew 22346 Dec 21 10:17 tests/test_package_manifests.py
```

---

### 2.3 Workflow Validation (`release.yml` & `ci.yml`)

**Exit code:** `0`

```text
=== .github/workflows/release.yml ===
PyYAML safe_load: OK (jobs: ['lint-and-audit', 'test', 'build', 'package-manifests', 'release', 'publish-homebrew', 'publish-scoop', 'publish-winget'])
uses: entries (26 total), unpinned: 0
Unique remote uses: actions:
  [pre-existing] Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0
  [spec-4] actions/checkout@11d5960a326750d5838078e36cf38b85af677262
  [spec-4] actions/download-artifact@d3f86a106a0bac45b974a628896c90dbdf5c8093
  [spec-4] actions/upload-artifact@ea165f8d65b6e75b540449e92b4886f43607fa02
  [pre-existing] dtolnay/rust-toolchain@39008827e6b4319a349e9a42dfc90579dd25f1ca
  [spec-4] softprops/action-gh-release@3bb12739c298aeb8a4eeaf626c5b8d85266b0e65
  [pre-existing] taiki-e/install-action@fe3acb53a98b62c772db35de75ce0e4595e7ca8c
${{ ... }} inside run: blocks: 6
  [build] Build CLI release binary (kfx-conv): ['${{ matrix.target }}']
  [build] Build GUI release binary (kfx-studio): ['${{ matrix.target }}']
  [build] Smoke-test native release binary (Unix): ['${{ matrix.target }}', '${{ matrix.target }}', '${{ matrix.target }}', '${{ matrix.target }}', '${{ matrix.target }}']
  [build] Smoke-test native release binary (Windows): ['${{ matrix.target }}', '${{ matrix.target }}', '${{ matrix.target }}']
  [build] Package release archive (Unix): ['${{ matrix.target }}', '${{ matrix.target }}', '${{ matrix.target }}']
  [build] Package release archive (Windows): ['${{ matrix.target }}', '${{ matrix.target }}', '${{ matrix.target }}']
bash -n checks in release.yml: 15 checked, 0 failed
  [lint-and-audit] Verify tag matches Cargo.toml version: OK
  [build] Smoke-test native release binary (Unix): OK
  [build] Package release archive (Unix): OK
  [package-manifests] Generate and verify combined checksums: OK
  [package-manifests] Resolve package version: OK
  [package-manifests] Generate and validate package manifests: OK
  [package-manifests] Pack package manifests archive: OK
  [release] Remove per-archive checksum files: OK
  [release] Verify release archives against checksums: OK
  [publish-homebrew] Check Homebrew tap credentials: OK
  [publish-homebrew] Update Homebrew tap repository: OK
  [publish-scoop] Check Scoop bucket credentials: OK
  [publish-scoop] Update Scoop bucket repository: OK
  [publish-winget] Check WinGet credentials: OK
  [publish-winget] Fork, sync, and submit PR to microsoft/winget-pkgs: OK

=== .github/workflows/ci.yml ===
PyYAML safe_load: OK (jobs: ['lint-and-format', 'test', 'coverage', 'build-and-docs', 'security-audit'])
uses: entries (20 total), unpinned: 0
Unique remote uses: actions:
  [pre-existing] Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0
  [spec-4] actions/checkout@11d5960a326750d5838078e36cf38b85af677262
  [spec-4] actions/upload-artifact@ea165f8d65b6e75b540449e92b4886f43607fa02
  [pre-existing] dtolnay/rust-toolchain@39008827e6b4319a349e9a42dfc90579dd25f1ca
  [pre-existing] taiki-e/install-action@fe3acb53a98b62c772db35de75ce0e4595e7ca8c
${{ ... }} inside run: blocks: 0

=== Artifact Glob Verification ===
Build artifacts: ['release-x86_64-unknown-linux-gnu', 'release-aarch64-apple-darwin', 'release-x86_64-pc-windows-msvc']
package-manifests uploads: ['package-manifests', 'release-checksums', 'package-manifests-archive']
  [package-manifests] Download build artifacts pattern='release-*-*-*':
    matches build artifacts: ['release-x86_64-unknown-linux-gnu', 'release-aarch64-apple-darwin', 'release-x86_64-pc-windows-msvc'] (all=True)
    matches pm uploads (should be []): []
  [release] Download build artifacts pattern='release-*-*-*':
    matches build artifacts: ['release-x86_64-unknown-linux-gnu', 'release-aarch64-apple-darwin', 'release-x86_64-pc-windows-msvc'] (all=True)
    matches pm uploads (should be []): []

=== Security Audit: permissions & persist-credentials ===
release.yml top-level permissions: {'contents': 'read'}
  job lint-and-audit: permissions=<inherited>
    checkout 'Checkout repository': persist-credentials=False
  job test: permissions=<inherited>
    checkout 'Checkout repository': persist-credentials=False
  job build: permissions=<inherited>
    checkout 'Checkout repository': persist-credentials=False
  job package-manifests: permissions={'contents': 'read'}
    checkout 'Checkout repository': persist-credentials=False
  job release: permissions={'contents': 'write'}
  job publish-homebrew: permissions={'contents': 'read'}
  job publish-scoop: permissions={'contents': 'read'}
  job publish-winget: permissions={'contents': 'read'}
```

**Note on `${{ ... }}` in `run:` blocks:** `git diff .github/workflows/release.yml` starts after line 217, confirming all 6 `${{ matrix.target }}` interpolations are strictly **pre-existing** in the untouched `build` job. All newly added/modified jobs (`package-manifests`, `release`, `publish-homebrew`, `publish-scoop`, `publish-winget`) and all of `ci.yml` contain **0** `${{ ... }}` interpolations in `run:` blocks.

**Secret-gating & repo-slug dry-runs (exit code `0`):**
```text
publish-homebrew (unset TAP_TOKEN): rc=0, output='enabled=false', stdout='::notice::HOMEBREW_TAP_TOKEN not configured; skipping Homebrew tap update.'
publish-homebrew (set TAP_TOKEN): rc=0, output='enabled=true', no token leaked
publish-scoop (unset BUCKET_TOKEN): rc=0, output='enabled=false', stdout='::notice::SCOOP_BUCKET_TOKEN not configured; skipping Scoop bucket update.'
publish-scoop (set BUCKET_TOKEN): rc=0, output='enabled=true', no token leaked
publish-winget (unset GH_TOKEN): rc=0, output='enabled=false', stdout='::notice::WINGET_TOKEN not configured; skipping WinGet PR submission.'
publish-winget (set GH_TOKEN): rc=0, output='enabled=true', no token leaked
TAP_REPO validation edge cases: 10/10 OK
```

---

### 2.4 Rust Regression Sanity Check

**Command:** `cargo fmt -- --check && cargo test --lib --no-default-features`
**Exit code:** `0`

```text
cargo fmt: OK
   Compiling kfx-converter v0.1.4 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 27.53s
     Running unittests src/lib.rs (target/debug/build/kfx-converter/001754c221d26be2/out/kfx_converter-001754c221d26be2)

running 445 tests
...
test result: ok. 445 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 15.41s
```

---

### 2.5 Working Tree & Scope Audit

**Command:** `git status --short && git diff --stat`
**Exit code:** `0`

```text
 M .github/workflows/ci.yml
 M .github/workflows/release.yml
 M README.md
 M docs/CLI_GUIDE.md
?? docs/specs/spec-package-manager-distribution.md
?? packaging/
?? scripts/
?? tests/test_package_manifests.py
```

```text
 .github/workflows/ci.yml      |   3 +
 .github/workflows/release.yml | 386 +++++++++++++++++++++++++++++++++++++++++-
 README.md                     |  29 +++-
 docs/CLI_GUIDE.md             |  22 +++
 4 files changed, 432 insertions(+), 8 deletions(-)
```

- Zero changes to `src/`, `Cargo.toml`, or `Cargo.lock`.
- This report adds `docs/qa/qa-package-manager-distribution.md`.

---

## 3. Round 2 QA Verification (`2026-12-21T15:24:08Z`)

Re-verification following `backend-architect` fixes for the Phase 3 blocker (`publish-winget` `--force-with-lease` on shallow `--depth 1` clones) and scoped hardening suggestions (`.gitignore`, `packaging/README.md`, symmetric `REPO_SLUG`/`VERSION` checks in `release.yml`, and `formula_path.resolve()` in `scripts/generate_package_manifests.py`).

### 3.1 Unit/Integration Test Suite (Round 2)

**Command:** `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_package_manifests.py" -v`
**Exit code:** `0`

```text
Ran 15 tests in 2.907s

OK
```

### 3.2 Bare-Repo Shallow-Clone `--force-with-lease` Simulation

Executed in `mktemp -d` (cleaned up via `trap 'rm -rf "$TMP"' EXIT`) using the exact `EXPECTED_OID` and `git push` lines extracted from `.github/workflows/release.yml` (`publish-winget`).
**Exit code:** `0`

```text
=== Extracted publish-winget push lines ===
EXPECTED_OID="$(git ls-remote --heads origin "refs/heads/${BRANCH}" | awk '{print $1}')"
git push --force-with-lease="refs/heads/${BRANCH}:${EXPECTED_OID}" origin "HEAD:${BRANCH}"
To file:///tmp/tmp.vkhi1PXEIF/remote.git
 * [new branch]      HEAD -> kfx-converter-0.1.4
Run 1 EXPECTED_OID=<empty>
Run 1 remote SHA: 3956a438e25def8aa1763611f02d376cc4c01efc
Run 2 confirmed shallow clone lacks refs/remotes/origin/kfx-converter-0.1.4
To file:///tmp/tmp.vkhi1PXEIF/remote.git
 + 3956a43...8050e68 HEAD -> kfx-converter-0.1.4 (forced update)
Run 2 EXPECTED_OID=3956a438e25def8aa1763611f02d376cc4c01efc (len=40)
Run 2 remote SHA: 8050e68d12d79dca66a2cea8b05fcd3f58b1a37c
Run 2 verified remote SHA updated: 3956a438e25def8aa1763611f02d376cc4c01efc -> 8050e68d12d79dca66a2cea8b05fcd3f58b1a37c
Run 3 (stale OID 3956a438e25def8aa1763611f02d376cc4c01efc) exit code: 1
To file:///tmp/tmp.vkhi1PXEIF/remote.git
 ! [rejected]        HEAD -> kfx-converter-0.1.4 (stale info)
error: failed to push some refs to 'file:///tmp/tmp.vkhi1PXEIF/remote.git'
Run 3 verified remote SHA unchanged: 8050e68d12d79dca66a2cea8b05fcd3f58b1a37c
```

- Run 1 (new branch): empty `EXPECTED_OID` creates branch cleanly.
- Run 2 (fresh shallow `--depth 1` clone lacking `refs/remotes/origin/kfx-converter-0.1.4`): 40-char `EXPECTED_OID` succeeds and updates remote SHA.
- Run 3 (negative lease guard): stale mismatched `EXPECTED_OID` rejected with exit code `1` (`stale info`), remote SHA unchanged.

### 3.3 Workflow Re-Validation, Symmetric Checks & `formula_path.resolve()`

**Exit code:** `0`

```text
=== release.yml validation (Round 2) ===
PyYAML safe_load: OK (jobs: ['lint-and-audit', 'test', 'build', 'package-manifests', 'release', 'publish-homebrew', 'publish-scoop', 'publish-winget'])
uses: 26 total, unpinned: 0
bash -n: 15 checked, 0 failed
${{ ... }} in run: blocks: 6 (by job: ['build'])
Zero ${{ ... }} in all added/modified jobs: OK

=== Symmetric validation checks (publish-homebrew, publish-scoop, publish-winget) ===
  publish-homebrew: validates TAP_REPO=True, validates VERSION=True
    -> 14/14 cases OK
  publish-scoop: validates BUCKET_REPO=True, validates VERSION=True
    -> 14/14 cases OK
  publish-winget: validates REPO_SLUG=True, validates VERSION=True
    -> 14/14 cases OK

=== Relative --out-dir + ruby -c (formula_path.resolve()) check ===
  relative --out-dir with --validate (ruby -c via resolve()): OK
```

### 3.4 Acceptance Criterion #7 — Documentation Link & Command Consistency

**Exit code:** `0`

```text
README.md: 10/10 refs OK; relative links verified: ['LICENSE', 'packaging/README.md', 'LICENSE']
docs/CLI_GUIDE.md: 5/5 refs OK; relative links verified: ['../packaging/README.md']
packaging/README.md: 12/12 refs OK; relative links verified: []
```

Verified `packaging/README.md` includes initial-commit guidance for tap/bucket repos, classic PAT (`public_repo`) + one-time fork recommendation for WinGet, and exact local generator/`ruby -c`/`unittest` commands matching `README.md` and `docs/CLI_GUIDE.md`.

### 3.5 `.gitignore` & Working Tree Check (Round 2)

**Commands:** `git check-ignore -v scripts/__pycache__/foo.pyc && git status --short --untracked-files=all && git diff --name-only`
**Exit code:** `0`

```text
.gitignore:3:__pycache__/	scripts/__pycache__/foo.pyc
 M .github/workflows/ci.yml
 M .github/workflows/release.yml
 M .gitignore
 M README.md
 M docs/CLI_GUIDE.md
?? docs/qa/qa-package-manager-distribution.md
?? docs/specs/spec-package-manager-distribution.md
?? packaging/README.md
?? scripts/generate_package_manifests.py
?? tests/test_package_manifests.py
.github/workflows/ci.yml
.github/workflows/release.yml
.gitignore
README.md
docs/CLI_GUIDE.md
```

- Zero untracked `__pycache__`/`*.pyc` files.
- Zero changes to `src/`, `Cargo.toml`, or `Cargo.lock`.

---

## 4. Non-Blocking Observations

1. ~~**Pre-existing `scripts/__pycache__`**~~ — **Resolved in Round 2:** `.gitignore` now contains `__pycache__/` and `*.py[cod]`; `git check-ignore -v scripts/__pycache__/foo.pyc` matches `.gitignore:3:__pycache__/`.
2. **Pre-existing `${{ matrix.target }}` in `release.yml` `build` job:** All 6 occurrences are in the untouched `build` job; out of Stage 1 scope. Could optionally be moved to `env:` in a future hardening pass.
3. **Scoop `autoupdate.hash.find` separator:** Matches the spec (`([0-9a-fA-F]{64})\s+kfx-converter-x86_64-pc-windows-msvc\.zip`) verbatim and matches the text-mode (`  `) format emitted by `release.yml` on Windows (`"$hash  $stageDir.zip\n"`). It does not match binary-mode (` *`) lines.
4. **`actionlint` unavailable:** Not installed locally; GitHub Actions syntax/semantics were verified via PyYAML, pinned-SHA inspection, `bash -n`, glob matching, step dry-runs, and bare-repo shallow-clone git simulation.

---

## 5. Final Verdict

**PASS** — All Stage 1 deliverables and Round 2 fixes (including shallow-clone `--force-with-lease` safety, symmetric `REPO_SLUG`/`VERSION` checks, `formula_path.resolve()`, `.gitignore` hygiene, and AC #7 doc consistency) pass deterministic verification with zero regressions.
