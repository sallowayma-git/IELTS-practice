"""Replicate the signed GitHub channel to GitCode or Gitee Releases."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import tempfile
import time
import uuid
from http.client import HTTPException
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import quote, urlsplit
from urllib.request import Request, urlopen

from ota_channel import OTA_CHANNEL, ROOT, SAFE_NAME, add_mirror_source
from ota_channel_publish import Publication, ReleaseAssets, ensure_mirror_dependencies, verified_publication
from release_mirror import Fingerprint


def retry_delay(error: Exception, default: int) -> int:
    if isinstance(error, HTTPError):
        if error.code < 500 and error.code not in (408, 429):
            raise error
        wait = (error.headers or {}).get("Retry-After", "")
        if wait.isdigit():
            return min(60, max(default, int(wait)))
    return default


def template(repository: str, provider: str = "gitcode") -> str:
    parts = repository.split("/")
    if len(parts) != 2 or not all(SAFE_NAME.fullmatch(part) for part in parts):
        raise ValueError("mirror repository must be owner/repo")
    host = {"gitcode": "gitcode.com", "gitee": "gitee.com"}[provider]
    return f"https://{host}/{repository}/releases/download/{OTA_CHANNEL}/{{file}}"


class ReleaseMirror:
    installer_workers = 2
    provider: str
    api_host: str
    release_options: dict

    def __init__(self, repository: str, token: str):
        self.public = template(repository, self.provider)
        self.api = f"https://{self.api_host}/api/v5/repos/{repository}/releases"
        if not token:
            raise ValueError(f"missing OTA_{self.provider.upper()}_TOKEN")
        self.token = token
        try:
            release = self.read_api(f"tags/{OTA_CHANNEL}")
        except HTTPError as error:
            if error.code != 404:
                raise
            release = None
        # Gitee returns HTTP 200 with JSON null for a missing release.
        if release is None:
            fields = dict(tag_name=OTA_CHANNEL, name=OTA_CHANNEL, body="IELTS EVO signed OTA mirror",
                          **self.release_options)
            self.request("", "POST", json.dumps(fields).encode(), "application/json")
            release = self.read_api(f"tags/{OTA_CHANNEL}")
        if not release or release["tag_name"] != OTA_CHANNEL:
            raise ValueError("unexpected mirror release")
        self.assets = self.attachments(release)

    def request(self, route: str, method: str = "GET", data=None, content_type=None, length=None):
        request = Request(f"{self.api}/{route}" if route else self.api, method=method, data=data)
        if content_type:
            request.add_header("Content-Type", content_type)
        if length is not None:
            request.add_header("Content-Length", str(length))
        request.add_unredirected_header("Authorization", f"Bearer {self.token}")
        with urlopen(request, timeout=180 if data else 30) as response:
            if method == "GET":
                return json.load(response)

    def read_api(self, route: str):
        for delay in (2, 5):
            try:
                return self.request(route)
            except (OSError, HTTPException) as error:
                time.sleep(retry_delay(error, delay))
        return self.request(route)

    def public_digest(self, name: str, size: int | None) -> str:
        request = Request(self.public.replace("{file}", name), headers={"Cache-Control": "no-cache"})
        deadline = time.monotonic() + 5 * 60
        digest = hashlib.sha256()
        received = 0
        with urlopen(request, timeout=60) as response:
            declared = response.headers.get("Content-Length")
            while chunk := response.read1(256 * 1024):
                if time.monotonic() >= deadline:
                    raise TimeoutError("anonymous download exceeded its transfer budget")
                received += len(chunk)
                digest.update(chunk)
        # read1() can silently reach EOF before Content-Length. A short alias is not evidence of a change.
        if not received or (declared is not None and declared != str(received)) or (size is not None and size != received):
            raise HTTPException("incomplete anonymous download")
        return digest.hexdigest()

    def verify_public(self, name: str, expected: Fingerprint | None = None) -> str:
        # A mutable alias with no API digest needs a successful public read before replacement.
        size = expected.size if expected else self.assets[name].get("size")
        for attempt, delay in enumerate((0, 3, 10), 1):
            if delay:
                time.sleep(delay)
            try:
                actual = self.public_digest(name, size)
                if expected is None or actual == expected.sha256:
                    return actual
                reason = "SHA-256 mismatch"
            except (OSError, HTTPException) as error:
                reason = type(error).__name__
            print(f"{self.provider} anonymous download of {name}, attempt {attempt}: {reason}", flush=True)
        raise ValueError(f"{self.provider} anonymous download failed verification for {name}")

    def ensure(self, name: str, expected: Fingerprint, source, *, mutable: bool = False) -> None:
        asset = self.assets.get(name)
        if asset and (not mutable or asset.get("digest") == f"sha256:{expected.sha256}"):
            if asset.get("digest") and asset["digest"] != f"sha256:{expected.sha256}":
                raise ValueError(f"refusing to replace immutable asset {name}")
            self.verify_public(name, expected)
            return
        if asset and not asset.get("digest") and self.verify_public(name) == expected.sha256:
            return
        with tempfile.TemporaryDirectory() as directory:
            path = source(Path(directory) / name)
            if Fingerprint.file(path) != expected:
                raise ValueError(f"unexpected source bytes for {name}")
            if asset:
                self.request(f"{self.attachment_route}/{int(asset['id'])}", "DELETE")
            self.upload(name, path)
        self.verify_public(name, expected)

    def publish_alias(self, name: str, data: bytes) -> None:
        def write(path: Path) -> Path:
            path.write_bytes(data)
            return path

        self.ensure(name, Fingerprint(len(data), hashlib.sha256(data).hexdigest()), write, mutable=True)


class GitCodeMirror(ReleaseMirror):
    provider = "gitcode"
    api_host = "api.gitcode.com"
    release_options = {"release_status": "pre"}
    attachment_route = f"{OTA_CHANNEL}/attach_files"

    def attachments(self, release):
        return {a["name"]: a for a in release["assets"] if a.get("type") == "attach"}

    def upload(self, name: str, path: Path) -> None:
        target = self.read_api(f"{OTA_CHANNEL}/upload_url?file_name={quote(name)}")
        if urlsplit(target["url"]).scheme != "https":
            raise ValueError("expected an HTTPS upload URL")
        headers = {**target["headers"], "Content-Length": str(path.stat().st_size)}
        with path.open("rb") as stream:
            request = Request(target["url"], data=stream, headers=headers, method="PUT")
            with urlopen(request, timeout=180) as response:
                response.read()


class GiteeMirror(ReleaseMirror):
    provider = "gitee"
    api_host = "gitee.com"
    release_options = {"target_commitish": "main", "prerelease": True}

    def attachments(self, release):
        self.attachment_route = f"{int(release['id'])}/attach_files"
        return self.list_attachments()

    def list_attachments(self):
        assets = {}
        page = 1
        while True:
            batch = self.read_api(f"{self.attachment_route}?page={page}&per_page=100")
            assets.update((item["name"], item) for item in batch)
            if len(batch) < 100:
                return assets
            page += 1

    def ensure(self, name: str, expected: Fingerprint, source, *, mutable: bool = False) -> None:
        if not mutable and expected.size > 100_000_000:
            print(f"::warning::Gitee attachment limit exceeded for {name}. Other sources remain available.")
            return
        super().ensure(name, expected, source, mutable=mutable)

    def upload(self, name: str, path: Path) -> None:
        boundary = uuid.uuid4().hex
        header = (f'--{boundary}\r\nContent-Disposition: form-data; name="file"; filename="{name}"\r\n'
                  'Content-Type: application/octet-stream\r\n\r\n').encode()
        footer = f"\r\n--{boundary}--\r\n".encode()
        size = path.stat().st_size
        length = len(header) + size + len(footer)

        # A socket timeout alone never fires while a stalled link is still trickling bytes.
        def parts():
            started = time.monotonic()
            # Hosted runners sustained only 17–25 KB/s to Gitee on the 0.1.5 release.
            deadline = started + max(24 * 60, size / (12 * 1024))
            minimum_progress = min((size + 2) // 3, 4 * 1024 * 1024)
            checkpoint = started
            previous = 0
            yield header
            with path.open("rb") as stream:
                while chunk := stream.read(256 * 1024):
                    now = time.monotonic()
                    sent = stream.tell() - len(chunk)
                    if now - checkpoint >= 8 * 60 or now >= deadline:
                        print(f"Gitee {name}: sent {sent}/{size} bytes in {now - started:.0f}s", flush=True)
                        if now >= deadline or sent - previous < minimum_progress:
                            raise TimeoutError("Gitee upload exceeded its transfer budget")
                        checkpoint, previous = now, sent
                    yield chunk
            yield footer

        for attempt in range(2):
            print(f"Uploading {name} to Gitee (attempt {attempt + 1})", flush=True)
            try:
                self.request(self.attachment_route, "POST", parts(), f"multipart/form-data; boundary={boundary}", length)
                return
            except (OSError, HTTPException) as error:
                delay = retry_delay(error, 5)
                print(f"Gitee upload of {name} interrupted ({type(error).__name__}), checking attachments", flush=True)
                time.sleep(delay)
                # A lost response can mean the upload succeeded. The caller verifies the bytes.
                if name in self.list_attachments():
                    return
                if attempt:
                    raise


def live_publication(remote: ReleaseAssets) -> Publication:
    return verified_publication(remote.get("ota.json"), remote.get("ota.json.sig"), remote.get("latest.json"))


def sync(remote: ReleaseAssets, mirror: ReleaseMirror) -> None:
    # Read the live channel even on reruns of older builds.
    assets = remote.assets()
    publication = live_publication(remote)
    remote.mirror = mirror
    ensure_mirror_dependencies(remote, assets, publication)
    # Legacy workflow reruns used a different lock. Never delete an alias that changed during the copy.
    aliases = [("latest.json", publication.updater), ("ota.json.sig", publication.signature), ("ota.json", publication.body)]
    current = mirror.attachments(mirror.read_api(f"tags/{OTA_CHANNEL}"))
    if any(current.get(name, {}).get("id") != mirror.assets.get(name, {}).get("id") for name, _ in aliases):
        raise ValueError("mirror aliases changed during sync. Retry the current channel.")
    if live_publication(remote) != publication:
        raise ValueError("GitHub channel changed during sync. Retry the current channel before updating aliases.")
    for name, data in aliases:
        mirror.publish_alias(name, data)
    # Check the complete set against the signed bytes, including any aliases reused without a write.
    for name, data in aliases:
        mirror.verify_public(name, Fingerprint(len(data), hashlib.sha256(data).hexdigest()))
    if live_publication(remote) != publication:
        raise ValueError("GitHub channel advanced while replacing aliases. Retry the current channel.")
    print(f"Verified {mirror.provider} publication {publication.sequence} from run {publication.run_id}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("action", choices=("bake", "sync"))
    parser.add_argument("--provider", choices=("gitcode", "gitee"), default="gitcode")
    args = parser.parse_args()
    prefix = f"OTA_{args.provider.upper()}"
    repository = os.environ[f"{prefix}_REPOSITORY"]
    factory = GitCodeMirror if args.provider == "gitcode" else GiteeMirror
    if args.action == "bake":
        label = "GitCode" if args.provider == "gitcode" else "Gitee"
        add_mirror_source(ROOT / "src-tauri/ota/sources.json", template(repository, args.provider),
                          label, source_id=args.provider)
    else:
        mirror = factory(repository, os.environ.get(f"{prefix}_TOKEN", ""))
        sync(ReleaseAssets(OTA_CHANNEL), mirror)
