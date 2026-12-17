# Phase 10 Tauri Release Runbook

See the [EVO first-release audit](evo-first-release-audit.md) for the remaining acceptance checks.

The shipping product is the Tauri 2 application. Electron, Fastify, and the root
`file://` host are not release inputs.

## Required repository secrets

- `TAURI_SIGNING_PRIVATE_KEY` contains the encrypted Tauri updater signing key.
- `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` unlocks the private key.
- `TAURI_UPDATER_PUBKEY` supplies the matching encoded public key embedded in release builds.

These are the three repository Actions secrets for the community release.
Use the encrypted key contents in CI, never a path on the maintainer's computer.
Keep the password and a recoverable encrypted backup outside the repository.
Keep the same key pair for subsequent releases. A different public key cannot
authenticate updates to installed copies. Limit push access and protect release
tags and workflow changes before sharing the repository with other publishers.

Windows ships without Authenticode. macOS arm64 uses the Tauri
[ad-hoc identity](https://v2.tauri.app/distribute/sign/macos/#ad-hoc-signing)
without Apple notarization. Both still require signed OTA payloads and policy.
The release jobs select this mode explicitly with `--community`. They do not
consume Windows or Apple certificates. Adding certificate secrets alone will
not switch modes. A future signed distribution must sign sidecars before
hashing, restore native signature checks and notarize the final macOS image.

Repository variables

- `IELTS_EVO_TAURI_UPDATE_ENDPOINT`: optional HTTPS URL for the IELTS EVO
  `latest.json`. When unset, releases use
  `https://github.com/sallowayma-git/IELTS-practice/releases/download/ielts-evo-ota-stable/latest.json`.
  Local release preparation also accepts `TAURI_UPDATE_ENDPOINT` or `--endpoint`.

The private key must never be committed. A release fails before build if the private
key or updater public key is missing. Development builds remain explicitly
unconfigured and cannot download updates.

## Local sidecar and gate prerequisites

For a clean clone or GitHub source ZIP, complete the [README setup](../../README.md#开发前置)
first: native system dependencies, Rust stable, Node/npm, the pinned Tauri CLI,
and an isolated Python 3.12 environment of the matching native architecture.
Run all commands from the repository root, using that same Python environment.

```text
npm --prefix apps/writing-vue ci --no-fund --no-audit
npm install --global @tauri-apps/cli@2.11.4 --no-fund --no-audit
python -m pip install --disable-pip-version-check -r agent-runtime-python/requirements-build.lock -r agent-runtime-python/requirements.lock
python developer/tests/ci/build_agent_runtime_sidecar.py --target <host-target>
```

Replace `<host-target>` with the matching row below. Omitting `--target` detects
the supported host automatically; it does not default every platform to Windows.
Cross-platform freezing is rejected, including running an x64 Python interpreter
for the macOS ARM64 target.

| Native host | Python architecture | Sidecar and Rust target | Community sidecar option |
| --- | --- | --- | --- |
| Windows x64 | x64 | `x86_64-pc-windows-msvc` | none |
| macOS Apple Silicon | arm64 | `aarch64-apple-darwin` | none |
| Linux x64 (release runner: Ubuntu 22.04) | x64 | `x86_64-unknown-linux-gnu` | none |

The builder freezes and smokes the native executable before publishing
`src-tauri/binaries/ielts-agent-runtime-<host-target>[.exe]` and
`ielts-agent-runtime-<host-target>.sha256`. Keep the pair together. An existing
manifest alone is not a prepared sidecar. Tauri's `build.rs` must continue to
verify the executable's SHA-256 against the manifest. Rebuild after runtime or
lock-file changes; never patch the manifest to bypass a failed build or smoke.
The smoke metrics of that run are written to
`target/agent-runtime-sidecar/smoke-report.json`; CI uploads this fresh report as
sidecar evidence and fails when it is missing. No report is committed.

Without a valid sidecar, a development `cargo build`/`cargo test` still succeeds:
`build.rs` prints a `cargo:warning`, leaves `externalBin` out of the build and
compiles a sentinel build ID, so the runtime refuses to start with an error that
names the freeze script. Release, packaging and CI jobs that build the sidecar set
`IELTS_REQUIRE_FROZEN_SIDECAR=1`; then a missing, mismatched or placeholder
sidecar (not a native executable of at least 1 MiB) fails the build.
The current independent smoke contract does not import the source package, so
no editable package installation or `PYTHONPATH` override is required.

For local validation, omit `--sign`, then run `tauri build --ci --no-bundle`.
For workspace tests, generate the frontend with
`npm --prefix apps/writing-vue run build` before `cargo test --workspace --locked`.
Sidecar preparation precedes every Tauri dev/build, workspace compilation, and
static suite that compiles Tauri. The [Windows regression instructions](../../README.md#windows-必需回归)
also install `tauri-driver` 2.0.6, download the matching EdgeDriver, and set the
explicit freshly built host path before the required static-then-native sequence.
Those local gates currently require Windows; native macOS/Linux packaging uses
the platform jobs below.

Each consuming CI/release job prepares its own sidecar: `tauri-ci.yml` static and
workspace jobs (plus an ad-hoc macOS 15 and Ubuntu 22.04 freeze-and-smoke
matrix that the PR `CI result` requires), `release.yml` shipping and workspace jobs, and each native release
matrix job. Job `needs` dependencies do not transfer files. A transferred artifact
would still need the matching platform/architecture, executable, and manifest.
The community jobs freeze the sidecar once per target and verify its hash
from each packaged host. PyInstaller signs its macOS executable ad hoc.
Tauri copies it into Contents/MacOS without rewriting those bytes. Linux needs
the DBus development package at build time and a Secret Service provider for
persistent API credentials. Its default data location is
`$XDG_DATA_HOME/ielts-evo` or `~/.local/share/ielts-evo`.
On macOS, use a writable Applications folder for in-place updates.

The release sibling [#172 acceptance](https://github.com/sallowayma-git/IELTS-practice/issues/172)
links the [three-platform native run](https://github.com/sallowayma-git/IELTS-practice/actions/runs/34624179018)
and the [actual release shipping/workspace gates](https://github.com/sallowayma-git/IELTS-practice/actions/runs/34624175205),
tested at `86ee69206633aac6e1ea3920e633e08da0a1cbb8` and integrated with the identical
tree at `7ab167472aefca02d2b53bdfcd66bd5649b53626`. These are unsigned development
acceptance results. A local Windows reproduction does not establish macOS/Linux
reproduction or production release readiness.

## Release

The two products share one repository. [IELTS Atlas publishing](https://github.com/sallowayma-git/IELTS-practice/blob/main/developer/doc/Web-Release.md)
uses signed `vX.Y.Z` tags on the frozen web tree and versioned downloads.
The Atlas workflow publishes with `--latest=false`. Only IELTS EVO uses Latest.

Merge the desktop candidate into `IELTS-EVO`. Normal branch CI remains enabled.
Wait for the push run of `tauri-ci` to finish on that commit before tagging.
A push of the `evo-vX.Y.Z` tag runs desktop acceptance, Rust workspace tests and visual
regressions in parallel. Preflight requires all three to pass. The bare version in Tauri, the
lockfiles and the OTA policy is `X.Y.Z`.

The release can reuse the static report from that exact branch push. The
shipping job checks the source repository, workflow, SHA, attempt, all gate
jobs and steps, toolchain, sidecar inputs, artifact digest and complete ordered
check list. A hosted image rotation alone permits reuse if Windows version,
MSVC version, compiler and linker hashes, SDK inventory and other inputs match.
Native drift reruns Vue builds, Cargo and platform checks. The partialReuse
field records the verified source and reused Node and Python checks. Other
mismatches, unreadable evidence and API failures trigger the full suite.
Find static and WebView evidence in release-gate-evidence and the isolated
browser matrix in release-visual-evidence. Manual runs default to full checks.
After branch CI passes, use verify_reuse=true on IELTS-EVO for a read-only
rehearsal. Manual runs cannot publish. Native WebView, visual, workspace,
sidecar, packaging and signing checks still run on the release path. Rust caches
from successful tags are scoped to the tag, so only failed tag jobs save them
for a retry. Branch cache writes remain enabled.

Windows static and workspace checks omit dev/test debug symbols while keeping
debug assertions and overflow checks. Static evidence records both settings.
The static feature matrix uses its own dependency cache. Workspace tests in
branch CI and Release use the same cache key within GitHub's ref visibility
rules. A fresh tag can still start cold. Check the restored key and size in
the Rust cache log and the per-command seconds in the static report. Desktop
acceptance and signed release builds keep their original release profiles.

[Manual dispatch](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#workflow_dispatch)
uses workflow paths registered on the default branch. Select `IELTS-EVO` for
**OTA content**. Select `main` for **Restore IELTS EVO Latest** to restore
the desktop release authenticated by the signed channel. If the channel
publication was interrupted, rerun the original tagged workflow first.

1. Set the same semantic version in `src-tauri/tauri.conf.json` and
   `src-tauri/Cargo.toml`. From the repository root, replace `X.Y.Z` with that
   version and run:

   ```powershell
   npm --prefix apps/writing-vue version X.Y.Z --no-git-tag-version
   cargo update --workspace
   ```

   The npm command updates `apps/writing-vue/package.json` and
   `apps/writing-vue/package-lock.json`. The Cargo command synchronizes the
   `ielts-evo-tauri` package version in `Cargo.lock` for the locked gates.
   Review and commit the matching version files and lockfiles together.

   Write the user-facing changes for that tag in
   `developer/docs/release-notes/vX.Y.Z.md`, using a short list within 4,000
   characters. CI reads this file from the tagged checkout on both the first
   publication and a rerun. When it is absent or blank, the app omits the
   update notes and the GitHub release displays its installation instructions.
2. Complete the local sidecar, release host build, and Windows driver preparation
   above, then run the required gates in order:

   ```powershell
   python developer/tests/ci/run_static_suite.py
   python developer/tests/e2e/suite_practice_flow.py
   ```

3. Check the exact candidate and both remote tag names. Use an unused version
   above the current EVO version. Atlas tags do not reserve desktop versions.

   ```powershell
   $version = (Get-Content -Raw src-tauri/tauri.conf.json | ConvertFrom-Json).version
   $tag = "evo-v$version"
   git fetch origin IELTS-EVO
   git status --short
   git rev-parse HEAD origin/IELTS-EVO
   python developer/tests/ci/prepare_tauri_release.py --check-version --tag $tag
   git ls-remote --tags origin "refs/tags/$tag" "refs/tags/ota-$tag"
   gh secret list
   ```

   Expect a reviewed clean tree, identical commits, matching versions including
   both lockfiles, unused tag names, and the three OTA secret names. Only after
   approval, create and push the single annotated tag from that commit.

   ```powershell
   git tag -a $tag origin/IELTS-EVO -m "IELTS EVO $version"
   git push --no-follow-tags origin "refs/tags/$tag"
   ```

   The production preflight rejects tags outside the history of `IELTS-EVO`.
4. The release workflow builds Windows, macOS arm64, and Linux bundles. Each job
   first freezes its matching native sidecar and manifest, then verifies an
   installable package and every updater artifact's matching `.sig`
   before it can complete. With `createUpdaterArtifacts: true`, Tauri 2 signs the
   Windows `.exe`/`.msi` and Linux `.AppImage`/`.deb`/`.rpm` files directly.
   macOS uses `.app.tar.gz`. Windows/Linux v1-compatible wrappers are not release
   inputs. The pinned [Tauri CLI signing implementation](https://github.com/tauri-apps/tauri/blob/tauri-cli-v2.11.4/crates/tauri-cli/src/bundle.rs)
   defines these artifacts.
5. Verify both extracted Windows installers, the macOS app and all three
   Linux formats. If [linuxdeploy](https://github.com/linuxdeploy/linuxdeploy/blob/master/src/core/appdir.cpp)
   rewrites the sidecar RPATH, CI restores the original executable in the
   AppImage and signs the rebuilt image before verification. The host checks
   its sidecar identity. The gate compares the
   configured resources with the source bytes and smokes each sidecar. The macOS
   job also verifies the OTA archive and mounts the rebuilt DMG read-only. It
   checks the Applications link, plain-text guide, executable first-launch
   helper, bundle identifier, strict code signature and host identity. The
   helper checks a separate copy without launching UI in CI. On Apple silicon,
   test a browser download, automatic installation via `2-首次打开.command`
   and manual installation if the helper itself is blocked. After launch,
   eject the image and reopen the installed copy
   in Finder. Follow the [Apple first-launch instructions](https://support.apple.com/zh-cn/102445)
   only for a trusted download. Record the alert, first launch and relaunch.
6. After verifying the updater signatures, CI stages the `evo-vX.Y.Z` desktop
   release with three files and links each one directly from the release body.

   | Platform | Download |
   | --- | --- |
   | Windows x64 | `IELTS-EVO-X.Y.Z-Windows-x64-Setup.exe` |
   | macOS Apple Silicon | `IELTS-EVO-X.Y.Z-macOS-Apple-Silicon.dmg` |
   | Linux x64 | `IELTS-EVO-X.Y.Z-Linux-x64.AppImage` |

   The release body explains how to identify the three supported architectures,
   lists common unsupported combinations, and shows how to run the AppImage.
   When the tag has update notes, the body includes them under 本版更新.
   GitHub also generates source archives for the tag.
7. The `ota-evo-vX.Y.Z` prerelease holds the Windows MSI, macOS updater archive,
   Linux DEB and RPM, updater signatures, and a versioned copy of `latest.json`.
   The manifest points to the desktop release for the NSIS and AppImage files,
   and to the prerelease for the other four update payloads. Optional object storage
   stores all six payloads under their versioned names.
8. CI verifies both draft inventories and finishes any object storage sync before attaching
   `latest.json` to the prerelease. If publication stops after that upload,
   rerunning the workflow verifies and reuses the staged assets. Once the two
   releases are downloadable, CI updates `ielts-evo-ota-stable` and marks `evo-vX.Y.Z` the
   latest desktop release. The signed reinstall link points to `evo-vX.Y.Z` as
   soon as the channel is published, even if the latest marker still needs
   to be promoted. Existing historical releases keep their downloads.
9. After the channel lock is released, `dispatch-mirrors` starts a separate
   `OTA content` run with `packs=mirrors-only` on `IELTS-EVO` when GitCode or
   Gitee is configured. Check the provider jobs separately. If dispatch fails,
   verify GitHub Latest and the channel, then retry just the dispatch job.
   See [mirror recovery](ADR-OTA-Tiered-Updates.md#free-distribution) for retries.

## Post-publication acceptance

Check the three desktop links and the six updater signatures. Fetch
`ota.json` and `ota.json.sig` from the EVO channel through GitHub, ghfast and
gh-proxy. Verify the signature and the SHA-256 binding of `latest.json`.
The first installed build should report the current version. Test a content
update in-session, then a higher signed version with an install, restart and
data check. A raised `minOtaVersion` must present the signed reinstall link.
Use an isolated test channel for artificial versions or forced-reinstall tests.

## Install and restart

The Settings update dialog calls Rust commands only. Rust checks the configured
endpoint, downloads the package, verifies its signature, and stages it for
installation. The restart command rechecks the signed policy before installing.
On Windows a successful installer launch triggers application cleanup and exit.
If the installer fails to launch, the current app stays open and can retry with
the staged package.

## Rollback

Do not enable arbitrary updater downgrades. That turns an old signed artifact into a
replay attack.

Rollback is a forward release of stable code:

1. Branch from the last known-good source commit or revert the faulty changes.
2. Use the version and lockfile procedure above with a version higher than the
   faulty release.
3. Run all three shipping gates and publish the new signed tag normally.
4. Keep the faulty GitHub release available for audit, but remove it from the active
   update channel only after the forward rollback release is published.

Clients on the faulty version receive the stable code as a normal monotonic update;
signature verification and updater anti-downgrade protection remain intact.
