# ADR: Tiered OTA updates with mirror fallback

Status: accepted (2026-11-01)

## Decision

One signed channel manifest (`ota.json`) drives three update tiers. Every
download source is untrusted transport; the only trust root is the Tauri
updater public key compiled into the app.

| Tier | What changes | How it is applied | Restart |
|------|--------------|-------------------|---------|
| Content | Reading pack, writing topics | `.tar.gz` pack → app data → re-indexed into SQLite | No |
| App (OTA) | Rust core, Vue frontend, Python sidecar | Tauri updater, signed installer, passive install | Yes |
| Reinstall | Anything an in-place installer cannot migrate | Dialog links to download pages | Reinstall |

Rust is compiled into the executable, so "module" OTA is the Tauri updater
replacing the whole signed build (tens of MB) rather than hot-swapping
dynamic libraries: no ABI contract, no extra code-signing surface, no
antivirus heuristics on freshly written DLLs.

## Channel layout

The IELTS EVO channel is the GitHub prerelease `ielts-evo-ota-stable`. The default
update endpoint uses `/releases/download/ielts-evo-ota-stable/latest.json`. The
client and publisher require the signed manifest to name `ielts-evo-ota-stable`
as its channel. Even with a valid signature, a manifest from the former
`stable` channel cannot authorize this application. GitHub's latest release
link leads to the verified desktop downloads.

```
ota.json, ota.json.sig       signed with `tauri signer sign`
latest.json                  Tauri updater manifest of the newest release
content-<id>-<version>-<sha256>.tar.gz
ota-snapshot-<sequence>-<run-id>.json
```

`ota.json` fields: `app.version`, `app.minOtaVersion` (older installs must
reinstall), `app.minSupportedVersion` (older installs are told the update is
required), `app.installerSignatures[]`, `app.notes`, `app.downloadPages[]`,
`content[]` (`id`, `version`, `minAppVersion`, `file`, `sha256`, `size`).
Unknown fields are ignored. Application releases copy installer signatures
from the verified `latest.json` into the signed policy. Before installation
the client refreshes that policy and checks the updater JSON against
`publication.updaterSha256` and the selected installer against the signed
version and signature. When a legacy manifest has no `publication.updaterSha256`,
the client still checks content updates and directs any app upgrade to manual
installation from the public release for the signed version.
The signed download link opens the public release for `app.version`, and
the app receives only the change notes from that tag's checkout.

Pack versions are UTC `YYYYMMDDHHMM`. Release builds stamp the bundled packs'
`ota-pack.json` with the release commit time. A compatible downloaded pack
wins when its pack timestamp is newer than the bundled timestamp. Under the
shared publication lock, the app release checks that any winning channel
reading pack contains all exam IDs in the new bundle.

App and content publishers share a queue. A content job that would reuse the
current release's bundled minute or a published pack's minute waits for the
next UTC minute before stamping. The reading pack must preserve exams from
both the released app tag and the previous published pack.

Publishers stage and verify immutable payloads before creating a checkpoint.
The checkpoint stores the exact signed OTA bytes, their signature and the
updater JSON bound by a signed digest. The fixed GitHub and mirror file names
are updated after the checkpoint is durable. A rerun verifies the newest
checkpoint with the production updater public key and repairs these files
before composing another release. Rerunning a recorded publication resumes it
or leaves the newer checkpoint in effect. A legacy channel without a
checkpoint starts from its verified `ota.json` and `ota.json.sig` pair.

## Installer transfers

App publication adds optional `app.installerChunks[]` to the signed policy.
Each entry binds an installer signature to the total byte count, SHA-256,
chunk size and ordered SHA-256 hashes. Release jobs use 2 MiB chunks. A
retry hashes the frozen, verified assets. The ordinary `latest.json` and
whole-file signatures remain compatible with existing clients. A content
publication preserves the app entry.

Only a user-initiated download of at least 8 MiB with a matching map uses
parallel ranges. The client schedules up to three distinct sources from the
configured list. The first requests fetch useful ranges. Their throughput
includes connection and first-byte latency. Faster sources take more work.
Only an exact 206 range with the expected hash advances progress. A failed
source releases its range. If all range sources fail, the client retries
the complete installer using the original signed download path.

The client stores verified ranges in `ota/downloads/<sha256>/<index>.part`.
Pause or exit keeps finished ranges. Resume (Download after a restart)
refreshes the policy, selects the platform signature and rehashes cached
ranges. Checks and downloads prune parts older than seven days. Successful
assembly requires the whole-file digest and Tauri signature. The installer
is staged separately. Install and Restart rechecks authorization online and
verifies the staged bytes. A cache entry alone can never authorize install.

## Sources and mainland China

`src-tauri/ota/sources.json` lists URL templates: `{file}` for a mirror that
hosts files under their bare names, `{url}` for a proxy that wraps the GitHub
URL. The client probes every source for `ota.json` in parallel, keeps the
newest valid manifest (allowing 1.5 s after the canonical probe completes
and a valid answer is available), and downloads from the fastest source first, falling
back down the list. Self-hosters can drop an override at
`<app data>/ota/sources.json`.

### Free distribution

Production builds include GitHub and the ghproxy.net, ghfast.top and
gh-proxy.com proxies. Proxies wrap the original release URLs and depend on
GitHub upstream. Manual reinstall links remain on GitHub.

GitCode and Gitee independently replicate the channel without a custom domain.
After a successful application or content publication, `dispatch-mirrors` uses
`actions: write` to start a separate `OTA content` run on `IELTS-EVO`. The
dispatcher has no checkout, signing key, provider tokens or channel lock.

For initial setup or retry, run `gh workflow run ota-content.yml --ref IELTS-EVO -f packs=mirrors-only`
on the IELTS-EVO branch. The job checks this ref before checkout and before
receiving mirror tokens. This copies the current signed GitHub
release with read-only GitHub access, without signing or publishing content.
The two jobs report errors independently. The default branch's workflow
form may still show the older description for the packs input.

| GitHub Actions repository variable | Public repository | Actions secret |
| --- | --- | --- |
| `OTA_GITCODE_REPOSITORY` | `SINGLE_csdn404/IELTS-practice` | `OTA_GITCODE_TOKEN` |
| `OTA_GITEE_REPOSITORY` | `SINGLEgitee/IELTS-practice` | `OTA_GITEE_TOKEN` |

1. Reserve the tag and release `ielts-evo-ota-stable` on each public repository.
   The first sync creates a missing release. Gitee uses `main` as the target.
2. Configure each token with permission to manage releases on its own mirror.
   Each repository variable enables a public URL in future release builds.
   Existing installations need an app update to discover a new source.
3. Check the provider jobs in the resulting `mirrors-only` run. Each provider
   has its own queue. Both can run concurrently with a new GitHub publication.
   Each reads the signed live channel, verifies and copies referenced packs
   and up to two updater payloads at a time, then rechecks the signed GitHub
   channel and destination attachment IDs. If either changed, the job stops
   before replacing aliases. Otherwise it replaces changed
   `latest.json`, `ota.json.sig` and `ota.json` in that order. It checks
   anonymous download lengths and SHA-256 digests, then verifies the three
   aliases together and confirms that GitHub still serves that publication.
   No DMG or separate download page
   is published. The installer URLs in `latest.json` remain unchanged.
4. Gitee skips payloads above 100,000,000 bytes, including the current Linux
   AppImage. The unchanged signed metadata lets the client try the other
   sources for these files. Monitor the [Gitee attachment quota](https://help.gitee.com/repository/release/create)
   before publication. Neither mirror automatically deletes old payloads.
5. Mirror errors do not fail the GitHub publication. During replacement
   clients may temporarily reject an incomplete manifest pair and fall
   back to another source. Retry the failed provider job or dispatch
   `mirrors-only` again. Each retry reads the current signed publication and
   verifies existing immutable files. Gitee checks for a committed attachment
   after an interrupted upload before attempting another transfer. A persistent
   anonymous download or checksum failure fails the provider job. Unset a provider's variable
   to stop its sync and omit it from future builds.

### Optional object storage

An alternative is an S3-compatible bucket (Tencent COS, Aliyun OSS)
behind a CDN domain. Configure once:

| Kind | Name | Example |
|------|------|---------|
| variable | `IELTS_EVO_OTA_MIRROR_TEMPLATE` | `https://ota.example.cn/ielts-evo-ota-stable/{file}` (baked into release builds) |
| variable | `OTA_MIRROR_BUCKET` | `ielts-ota-1250000000` |
| variable | `IELTS_EVO_OTA_MIRROR_PREFIX` | `ielts-evo-ota-stable` (default) |
| variable | `OTA_MIRROR_ENDPOINT` | `https://cos.ap-shanghai.myqcloud.com` |
| variable | `OTA_MIRROR_REGION` | `ap-shanghai` |
| secret | `OTA_MIRROR_ACCESS_KEY_ID` / `OTA_MIRROR_SECRET_ACCESS_KEY` | credentials for object uploads and metadata reads, including bucket listing to distinguish missing objects from denied access |

Use a mirror path separate from the former channel. Update its public URL
template along with the object prefix. Changing the bucket or prefix
rehydrates the current channel from the GitHub
release assets. The publisher verifies the signed policy and restores every
referenced content pack and installer before writing the mirror aliases.
Recovery checks the installer files and signatures referenced by the historical
updater manifest. New app releases require all six signed updater packages.
Configure the CDN to revalidate `latest.json`, `ota.json` and `ota.json.sig`
and forward the origin's object length and SHA-256 metadata on HEAD requests.
When the CDN strips the metadata, verification reads and hashes the object at
the public URL.

The object storage settings are independent of GitCode.

## Runbooks

- **Publish question updates:** edit the packs under `assets/`, merge, then run
  the *OTA content* workflow on `IELTS-EVO` with the slots to publish. Reading packs must keep
  every existing exam (history rows point at them); the tool and the client
  both refuse a pack that drops one.
- **Ship an app release.** Tag `evo-vX.Y.Z`. The desktop release contains Windows
  x64 NSIS, macOS Apple Silicon DMG, and Linux x64 AppImage. The `ota-evo-vX.Y.Z`
  prerelease holds the MSI, macOS updater archive, DEB, RPM, and all updater
  signatures. `latest.json` points to the tagged payloads and is attached to
  `ota-evo-vX.Y.Z` after both draft inventories and any configured mirror are ready.
  Reruns recover from that manifest. The publication job publishes both sets of
  files, updates the signed `ielts-evo-ota-stable` channel, and then sets the desktop
  release as Latest. IELTS Atlas uses independent `vX.Y.Z` tags. Publish future Atlas
  releases with `--latest=false`. Signed reinstall URLs always use the exact EVO tag.
- **Initialize IELTS EVO updates.** Publish the first signed IELTS EVO desktop
  release before the first standalone content publication. Use an unused
  version tag. Keep the updater key pair consistent across releases. The current community
  installers use ad-hoc signing on macOS and no Authenticode on Windows.
  Run **OTA content** on `IELTS-EVO` using the form registered on `main`.
  The Rust client and publisher limit manifests to 256 KiB, content archives
  to 256 MiB and installer downloads to 512 MiB.
- **Force a reinstall:** before tagging, raise `minOtaVersion` in
  `src-tauri/ota/release-policy.json` to the new version (installs below it see
  the reinstall dialog). Raise `minSupportedVersion` to mark the update as
  required.

## Failure behaviour

- No updater key (dev builds): every tier reports "unconfigured".
- All sources down: the dialog shows each source's error; nothing changes.
- A pack fails its hash, marker or import: the previous pack stays active and
  the version directory is discarded.
- A downloaded pack fails at startup: it is deactivated and the bundled pack
  seeded instead. Only a broken bundled pack is fatal, as before.
