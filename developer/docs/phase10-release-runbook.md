# Phase 10 Tauri Release Runbook

The shipping product is the Tauri 2 application. Electron, Fastify, and the root
`file://` host are not release inputs.

## Required repository secrets

- `TAURI_SIGNING_PRIVATE_KEY`: Tauri updater signing private key or key path.
- `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: password for the private key.
- `TAURI_UPDATER_PUBKEY`: the matching encoded public key embedded in release builds.
- `WINDOWS_CERTIFICATE`: base64 PKCS#12 Authenticode certificate.
- `WINDOWS_CERTIFICATE_PASSWORD`: PKCS#12 password.
- `WINDOWS_CERTIFICATE_THUMBPRINT`: 40-character SHA-1 certificate thumbprint.
- `APPLE_CERTIFICATE`: base64 Developer ID Application PKCS#12 certificate.
- `APPLE_CERTIFICATE_PASSWORD`: PKCS#12 password.
- `APPLE_SIGNING_IDENTITY`: Developer ID Application identity.
- `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID`: notarization credentials.

Repository variables

- `IELTS_EVO_TAURI_UPDATE_ENDPOINT`: optional HTTPS URL for the IELTS EVO
  `latest.json`. When unset, releases use
  `https://github.com/sallowayma-git/IELTS-practice/releases/download/ielts-evo-ota-stable/latest.json`.
  Local release preparation also accepts `TAURI_UPDATE_ENDPOINT` or `--endpoint`.
- `WINDOWS_TIMESTAMP_URL`: HTTPS Authenticode timestamp service. This variable is
  required for Windows releases.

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

| Native host | Python architecture | Sidecar and Rust target | Production sidecar option |
| --- | --- | --- | --- |
| Windows x64 | x64 | `x86_64-pc-windows-msvc` | `--sign` |
| macOS Apple Silicon | arm64 | `aarch64-apple-darwin` | `--sign` |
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
workspace jobs (plus an unsigned macOS 14 and Ubuntu 22.04 freeze-and-smoke
matrix that the PR `CI result` requires), `release.yml` shipping and workspace jobs, and each native release
matrix job. Job `needs` dependencies do not transfer files. A transferred artifact
would still need the matching platform/architecture, executable, and manifest.
Production Windows/macOS jobs import their certificates first and pass `--sign`:
the builder signs and verifies the staged bytes before hashing and smoking them.
Linux produces its native executable and manifest without that option. Existing
host signing, notarization, bundle, and updater verification remain required.

The release sibling [#172 acceptance](https://github.com/sallowayma-git/IELTS-practice/issues/172)
links the [three-platform native run](https://github.com/sallowayma-git/IELTS-practice/actions/runs/34624179018)
and the [actual release shipping/workspace gates](https://github.com/sallowayma-git/IELTS-practice/actions/runs/34624175205),
tested at `86ee69206633aac6e1ea3920e633e08da0a1cbb8` and integrated with the identical
tree at `7ab167472aefca02d2b53bdfcd66bd5649b53626`. These are unsigned development
acceptance results. A local Windows reproduction does not establish macOS/Linux
reproduction or production release readiness.

## Release

Before creating a version tag, run the complete release gates on the candidate
branch:

```powershell
gh workflow run release.yml --ref <candidate-branch>
```

A manual run executes the same `shipping-gate` and `rust-test` jobs as a tag
release. Both jobs prepare a fresh Windows sidecar in their own workspace before
Tauri compilation. The shipping job runs the static suite, shared visual assertion
tests, all 17 visual scripts, and the packaged native practice flow; the workspace
job then runs the complete Rust test suite. Reports, screenshots, native driver
diagnostics, the tested host, and its matching sidecar are uploaded as evidence.

Manual runs have read-only repository permissions and skip the complete signing,
release attachment, and publication jobs, including when dispatched on a tag.
Only a `v*` tag push can enter those jobs. Passing a manual run establishes the
shipping and workspace gates; production signatures, notarization, signed bundle
and updater verification, and installed update/restart acceptance still require
their actual release evidence.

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

3. Push an annotated `vX.Y.Z` tag. The tag must match all three shipping versions.
4. The release workflow builds Windows, macOS arm64, and Linux bundles. Each job
   first freezes its matching native sidecar and manifest, then verifies an
   installable package and every updater artifact's matching `.sig`
   before it can complete. With `createUpdaterArtifacts: true`, Tauri 2 signs the
   Windows `.exe`/`.msi` and Linux `.AppImage`/`.deb`/`.rpm` files directly;
   macOS uses `.app.tar.gz`. Windows/Linux v1-compatible wrappers are not release
   inputs. The pinned [Tauri CLI signing implementation](https://github.com/tauri-apps/tauri/blob/tauri-cli-v2.11.4/crates/tauri-cli/src/bundle.rs)
   defines these artifacts.
5. Windows additionally passes `signtool verify`; macOS passes strict `codesign`
   verification and Gatekeeper `spctl` assessment after notarization.
6. After verifying the updater signatures, CI stages the `vX.Y.Z` desktop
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
7. The `ota-vX.Y.Z` prerelease holds the Windows MSI, macOS updater archive,
   Linux DEB and RPM, updater signatures, and a versioned copy of `latest.json`.
   The manifest points to the desktop release for the NSIS and AppImage files,
   and to the prerelease for the other four update payloads. An optional mirror
   stores all six payloads under their versioned names.
8. CI verifies both draft inventories and finishes mirroring before attaching
   `latest.json` to the prerelease. If publication stops after that upload,
   rerunning the workflow verifies and reuses the staged assets. Once the two
   releases are downloadable, CI updates `ielts-evo-ota-stable` and marks `vX.Y.Z` the
   latest desktop release. The signed reinstall link points to `vX.Y.Z` as
   soon as the channel is published, even if the latest marker still needs
   to be promoted. Existing historical releases keep their downloads.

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
3. Run both shipping gates and publish the new signed tag normally.
4. Keep the faulty GitHub release available for audit, but remove it from the active
   update channel only after the forward rollback release is published.

Clients on the faulty version receive the stable code as a normal monotonic update;
signature verification and updater anti-downgrade protection remain intact.
