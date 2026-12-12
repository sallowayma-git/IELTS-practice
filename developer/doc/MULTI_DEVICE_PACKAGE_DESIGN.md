# Multi-device GitHub Package design

Status: **public publication approved; package contents limited to runtime files**.

This design targets `product/multi-device`. The release must pass application,
container-content and PostgreSQL acceptance checks, then demonstrate anonymous
pulls before it is considered ready for deployment.

## Delivery contract

| Item | Proposed behavior |
| --- | --- |
| Registry | GitHub Container Registry, as a GitHub Package |
| Image | `ghcr.io/sallowayma-git/ielts-practice-multi-device` |
| Platforms | Linux `amd64` and `arm64` |
| Versions | `sha-<full commit SHA>`, a rolling `latest`, and the registry digest |
| Application | Existing Node.js 24 backend, committed frontend bundles and assets |
| Database | Separate PostgreSQL 16 container with a named persistent volume |
| Deployment | Standalone Compose file; no Git checkout or local application build |
| Default listener | `127.0.0.1:3000`; explicit LAN binding when needed |
| Registration | Existing `first-user` default |
| Secrets | Generated on the deployment host; preserved across upgrades |
| Visibility | **Public**, with anonymous pulls verified by the release workflow |

The package contains application software and committed question-bank content.
User accounts, sessions, practice history and deployment credentials are created
at runtime and remain outside the image. PostgreSQL is not published on a host
port in the package Compose file. The application runs as the existing non-root
`node` user, applies pending migrations at startup and provides the same UI/API.

## Content boundary

Included: tracked reading questions and explanations, the shared listening
practice page and player code, backend code and migrations, frontend bundles,
stylesheets, the runtime fallback template, and applicable license files.

Excluded: local `ListeningPractice/`, ignored listening questions, audio and PDFs,
personal listening indexes, other untracked materials, `.env` files, credentials,
database backups, runtime user data, developer documentation, CI fixtures,
generation scripts, backend tests and deployment configuration. The Dockerfile
uses explicit copies and a separate production-dependency stage. GitHub Actions builds from a clean source
checkout; local ignored resources cannot enter that build automatically.

Optional Tor deployment remains on the existing source-build path. The first
package does not introduce another image or include local Tor identities.

A future local listening-resource mount would need an explicit mapping for the
manifest, generated question files and audio URLs, plus backend static serving
rules and browser verification. Mounting the repository-root `ListeningPractice/`
directory alone is insufficient: the current backend serves only `assets/`,
`css/`, `js/` and `templates/`. Resource injection is not implemented or included
in this release design. It must not silently change into uploading private local
resources to the registry.

## Public delivery

Anyone can pull the public package without a GitHub account, registry login or
repository write access. Application accounts remain independent of GitHub.
Publishing uses the workflow token with `packages: write`.

GHCR initially creates a package as private even when its linked repository is
public. The package administrator must set Public after first creation; later
versions retain that setting. The release workflow waits for initial visibility
configuration and verifies anonymous pulls for both platforms using an empty
Docker credential configuration. A private-only upload is not a completed release.

References: [GitHub Container Registry](https://docs.github.com/en/packages/working-with-a-github-packages-registry/working-with-the-container-registry)
and [publishing Docker images](https://docs.github.com/en/actions/tutorials/publish-packages/publish-docker-images).

## Build and release flow

The workflow is `.github/workflows/release-multi-device.yml`.

The workflow responds to application/resource/deployment changes
on `product/multi-device`. Other product branches and documentation-only changes
do not publish images. The initial activation itself matches the path filter.
Publishing is serialized, and the workflow uses pinned official action commits,
read-only checkout credentials and a job-scoped `packages: write` token. It does
not require adding a long-lived publishing PAT to repository secrets.

1. Validate committed bundles, JavaScript tests, backend tests, Python tests and
   reading data integrity.
2. Build and load an amd64 candidate using the existing production Dockerfile.
3. Start that image with the standalone package Compose configuration, an isolated
   PostgreSQL volume, generated credentials and an available loopback port.
4. Verify current static resources, registration limits, CSRF, independent device
   sessions, complete records and annotations, migration idempotency, persistence
   after restart, and the real browser multi-device synchronization flow.
5. Inspect the image filesystem for the runtime-only contract, clean up the
   isolated deployment and retain diagnostics. The inspection script stays
   outside the image and runs through stdin.
6. Build and push amd64 and arm64 images, with provenance and SBOM information.
7. Inspect the published manifest, verify anonymous pulls and record the commit,
   tags and digest.

The live PostgreSQL/browser acceptance runs on amd64. The initial design builds
arm64 through QEMU; it does not claim a native ARM end-to-end acceptance run.
Registry pull testing requires public visibility.

## Deployment and upgrades

The README contains the quick-start sequence: download one Compose file, generate
`.env` once, pull and start with health checks. No registry authentication is needed.

Users can set `IELTS_IMAGE` to a commit tag or digest. A digest provides the exact
artifact reference. Upgrade in the existing directory and Compose project, back
up PostgreSQL and `.env`, then pull and recreate the application. Never remove
the persistent volume as an upgrade step. Image rollback alone is insufficient
if a future release changes database compatibility.

Existing source deployments must retain their original Compose project name,
database volume and environment file when switching to the package Compose file.
The new default project name must not create a second empty database unnoticed.

## Release evidence

The GitHub Actions run records tests, runtime-image inspection, deployment
acceptance, architecture manifests and anonymous pull results. Its summary contains
the exact commit tag and digest. Deployment diagnostics are retained for 14 days.
An image is ready to distribute only after all these checks succeed.
