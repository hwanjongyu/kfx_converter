# 배포 및 패키지 매니저 릴리스 런북 (`RELEASE_RUNBOOK.md`)

> 이 문서는 `kfx_converter`의 **클린룸 전환(`e023df4`) + 1단계(패키지 매니저 자동화) + 2단계(Calibre 플러그인)** 이후 첫 정식 릴리스를 진행할 때 그대로 복사·실행할 수 있는 유지보수자용 절차서입니다.

관련 상세 문서:
- 패키지 매니저 파이프라인 구조 및 변수 상세: [`packaging/README.md`](../packaging/README.md)
- 릴리스 워크플로우: [`.github/workflows/release.yml`](../.github/workflows/release.yml)

---

## 0. 현재 사전 상태 (2026-12-21 기준)

- `main` 및 `origin/main`은 `e023df4`로 동기화되어 있으며, `wordwise_dict.bin`은 워킹 트리 및 전체 Git 히스토리에서 제거 완료되었습니다.
- 아직 생성되지 않은 항목:
  - `hwanjongyu/homebrew-tap` 저장소
  - `hwanjongyu/scoop-bucket` 저장소
  - `hwanjongyu/winget-pkgs` 포크 (`microsoft/winget-pkgs`)
  - GitHub Actions Secrets (`HOMEBREW_TAP_TOKEN`, `SCOOP_BUCKET_TOKEN`, `WINGET_TOKEN`)

---

## 1. 1회성 로컬 Git Upstream 설정

`git filter-repo` 이후 `origin`을 재등록해 로컬 `main` 추적 설정이 빠져 있으므로 아래 1줄을 실행합니다.

```bash
git branch --set-upstream-to=origin/main main
git status -sb   # ## main...origin/main 확인
```

---

## 2. 1회성 외부 GitHub 저장소 생성 및 포크

`gh` CLI 로그인 상태 확인:

```bash
gh auth status
```

### 2.1 Homebrew Tap & Scoop Bucket 저장소 생성 (초기 커밋 포함)

> 신설 저장소는 기본 브랜치가 있어야 릴리스 워크플로우가 `Formula/`·`bucket/` 파일을 커밋·푸시할 수 있으므로, `--add-readme`로 초기 커밋을 반드시 포함합니다.

```bash
gh repo create hwanjongyu/homebrew-tap --public --add-readme \
  --description "Homebrew tap for kfx-converter"

gh repo create hwanjongyu/scoop-bucket --public --add-readme \
  --description "Scoop bucket for kfx-converter"
```

### 2.2 WinGet 공식 저장소 포크

> 첫 자동 포크 시 GitHub 비동기 프로비저닝 레이스를 피하기 위해 미리 1회 포크해 두는 것을 권장합니다.

```bash
gh repo fork microsoft/winget-pkgs --clone=false
```

---

## 3. 1회성 GitHub Actions Secrets 등록

### 3.1 PAT 발급 (GitHub 웹)

`Settings → Developer settings → Personal access tokens → Tokens (classic)`에서 아래 권한으로 발급합니다.

- 권장 스코프: **`public_repo`** (Classic PAT)
- **`WINGET_TOKEN` 주의:** `publish-winget` 잡은 타 소유자 저장소(`microsoft/winget-pkgs`)에 PR을 열어야 하므로, Fine-grained PAT가 아니라 **Classic PAT (`public_repo`)**를 사용해야 합니다.
- 편의상 동일한 Classic `public_repo` PAT 1개를 아래 3개 시크릿 모두에 등록해도 됩니다. (더 좁은 분리를 원하면 `HOMEBREW_TAP_TOKEN`·`SCOOP_BUCKET_TOKEN`은 해당 저장소 `Contents: Read and write` Fine-grained PAT로 별도 발급 가능)

### 3.2 시크릿 등록 (`gh secret set`)

> 토큰은 절대 커밋·채팅·스크립트에 남기지 말고, 아래 명령의 대화형 프롬프트에 붙여 넣어 등록합니다.

```bash
gh secret set HOMEBREW_TAP_TOKEN --repo hwanjongyu/kfx_converter
gh secret set SCOOP_BUCKET_TOKEN --repo hwanjongyu/kfx_converter
gh secret set WINGET_TOKEN       --repo hwanjongyu/kfx_converter

# 등록 확인 (이름만 표시됨)
gh secret list --repo hwanjongyu/kfx_converter
```

> 참고: 시크릿이 미설정된 상태에서도 태그 릴리스 워크플로우는 실패하지 않고 해당 `publish-*` 잡만 `::notice::` 로그와 함께 건너뜁니다.

---

## 4. 클린룸 새 버전 릴리스 체크리스트

> **권장 버전: `v0.2.0`**
> 기존 `v0.1.4` 대비 **Option A(내장 사전 제거 및 온디바이스 `.klld` 추출 전환)**, **패키지 매니저 자동화(1단계)**, **Calibre 원클릭 플러그인(2단계)**이 모두 포함되어 있어 패치(`v0.1.5`)보다 마이너 버전(`v0.2.0`)을 권장합니다.

### 4.1 버전 동기화 (3곳)

1. **`Cargo.toml`**: `version = "0.2.0"`
2. **`Cargo.lock`**: 오프라인 갱신으로 `kfx-converter` 버전 동기화
   ```bash
   cargo update -p kfx-converter --offline
   ```
3. **`calibre-plugin/__init__.py`**: 두 상수 모두 동일 버전으로 수정
   ```python
   PLUGIN_VERSION = (0, 2, 0)
   PLUGIN_VERSION_STR = "0.2.0"
   ```

> `release.yml`은 태그 버전(`vX.Y.Z`)과 `Cargo.toml` 버전을 대조하며, `scripts/build_calibre_plugin.py`는 `Cargo.toml`과 `calibre-plugin/__init__.py`의 버전 일치를 강제 검증합니다.

### 4.2 태그 전 로컬 검증

```bash
cargo fmt -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --all-features
cargo test --locked --lib --no-default-features
PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_*.py" -v
PYTHONDONTWRITEBYTECODE=1 python3 scripts/build_calibre_plugin.py \
  --version 0.2.0 --out /tmp/kfx-converter-calibre-plugin.zip --validate
rm -f /tmp/kfx-converter-calibre-plugin.zip
```

### 4.3 커밋 · 태그 · 푸시

```bash
git add Cargo.toml Cargo.lock calibre-plugin/__init__.py
git commit -m "chore(release): bump version to v0.2.0"
git tag v0.2.0
git push origin main v0.2.0
```

---

## 5. 릴리스 후 검증

### 5.1 GitHub Actions `Release` 워크플로우 확인

```bash
gh run list --repo hwanjongyu/kfx_converter --workflow release.yml --limit 5
```

정상 실행 순서:
1. `lint-and-audit` → `test` → `build` (Linux / macOS arm64 / Windows x64)
2. `package-manifests` (`checksums.txt`, Homebrew/Scoop/WinGet 매니페스트, `kfx-converter-calibre-plugin.zip` 빌드·검증)
3. `release` (GitHub Release 생성 및 에셋 업로드)
4. `publish-homebrew` / `publish-scoop` / `publish-winget` (각 시크릿 설정 시 자동 반영)

### 5.2 Release 첨부 에셋 확인

```bash
gh release view v0.2.0 --repo hwanjongyu/kfx_converter --json assets --jq '.assets[].name'
```

포함되어야 할 파일:
- `kfx-converter-x86_64-unknown-linux-gnu.tar.gz`
- `kfx-converter-aarch64-apple-darwin.tar.gz`
- `kfx-converter-x86_64-pc-windows-msvc.zip`
- `kfx-converter-calibre-plugin.zip`
- `kfx-converter-package-manifests.tar.gz`
- `checksums.txt` (위 4개 배포 아카이브의 SHA-256 포함)

### 5.3 최종 사용자 설치 스모크 테스트

```bash
# macOS / Linux (Homebrew)
brew tap hwanjongyu/tap
brew install kfx-converter
kfx-conv --version

# Windows (Scoop)
scoop bucket add kfx https://github.com/hwanjongyu/scoop-bucket
scoop install kfx-converter
kfx-conv --version

# Windows (WinGet — microsoft/winget-pkgs PR 머지 후)
winget install hwanjongyu.KfxConverter

# Calibre 플러그인
calibre-customize -a kfx-converter-calibre-plugin.zip
calibre-customize -l | grep -i "KFX Converter"
```

### 5.4 (선택) 구버전 릴리스 바이너리 정리

`git filter-repo`로 Git 히스토리에서 `wordwise_dict.bin`을 제거하더라도, **과거 GitHub Releases(`v0.1.4` 이하)에 이미 첨부된 바이너리 파일**에는 이전 내장 사전이 포함되어 있습니다.

완전한 클린룸 배포를 원하면 `v0.2.0` 릴리스가 정상 공개·검증된 뒤 구버전 릴리스 에셋 또는 릴리스 자체를 정리할 수 있습니다.

```bash
# 현재 릴리스 목록 확인
gh release list --repo hwanjongyu/kfx_converter

# 예시: v0.1.4 이하 릴리스 에셋만 확인 후 직접 삭제 결정
# gh release delete v0.1.4 --repo hwanjongyu/kfx_converter --cleanup-tag
```
