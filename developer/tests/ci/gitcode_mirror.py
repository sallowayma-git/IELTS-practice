"""Replicate the signed GitHub channel to GitCode or Gitee Releases."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import tempfile
import time
import uuid
from pathlib import Path
from urllib.error import HTTPError, URLError
from urllib.parse import quote, urlsplit
from urllib.request import Request, urlopen

from ota_channel import OTA_CHANNEL, ROOT, SAFE_NAME, add_mirror_source
from ota_channel_publish import ReleaseAssets, ensure_mirror_dependencies, verified_publication
from release_mirror import Fingerprint


def template(repository: str, provider: str = "gitcode") -> str:
    parts = repository.split("/")
    if len(parts) != 2 or not all(SAFE_NAME.fullmatch(part) for part in parts):
        raise ValueError("mirror repository must be owner/repo")
    host = {"gitcode": "gitcode.com", "gitee": "gitee.com"}[provider]
    return f"https://{host}/{repository}/releases/download/{OTA_CHANNEL}/{{file}}"


class ReleaseMirror:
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
            release = self.request(f"tags/{OTA_CHANNEL}")
        except HTTPError as error:
            if error.code != 404:
                raise
            release = None
        # Gitee returns HTTP 200 with JSON null for a missing release.
        if release is None:
            fields = dict(tag_name=OTA_CHANNEL, name=OTA_CHANNEL, body="IELTS EVO signed OTA mirror",
                          **self.release_options)
            self.request("", "POST", json.dumps(fields).encode(), "application/json")
            release = self.request(f"tags/{OTA_CHANNEL}")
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

    def public_digest(self, name: str) -> str:
        with urlopen(self.public.replace("{file}", name), timeout=90) as response:
            return hashlib.file_digest(response, "sha256").hexdigest()

    def verify_public(self, name: str, expected: Fingerprint) -> None:
        # Check exactly what the unauthenticated desktop client receives.
        for delay in (0, 2, 5):
            time.sleep(delay)
            try:
                if self.public_digest(name) == expected.sha256:
                    return
            except (URLError, TimeoutError):
                pass
        raise ValueError(f"{self.provider} anonymous download failed verification for {name}")

    def ensure(self, name: str, expected: Fingerprint, source, *, mutable: bool = False) -> None:
        asset = self.assets.get(name)
        if asset and (not mutable or asset.get("digest") == f"sha256:{expected.sha256}"):
            if asset.get("digest") and asset["digest"] != f"sha256:{expected.sha256}":
                raise ValueError(f"refusing to replace immutable asset {name}")
            self.verify_public(name, expected)
            return
        if asset and not asset.get("digest") and self.public_digest(name) == expected.sha256:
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
        target = self.request(f"{OTA_CHANNEL}/upload_url?file_name={quote(name)}")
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
            batch = self.request(f"{self.attachment_route}?page={page}&per_page=100")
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
        length = len(header) + path.stat().st_size + len(footer)

        # Keep Content-Length, but bound each socket write on slow cross-border links.
        def parts():
            yield header
            with path.open("rb") as stream:
                yield from iter(lambda: stream.read(256 * 1024), b"")
            yield footer

        for attempt in range(2):
            print(f"Uploading {name} to Gitee (attempt {attempt + 1})", flush=True)
            try:
                self.request(self.attachment_route, "POST", parts(), f"multipart/form-data; boundary={boundary}", length)
                return
            except (URLError, TimeoutError, ConnectionError) as error:
                if attempt or (isinstance(error, HTTPError) and error.code < 500):
                    raise
                time.sleep(5)
                # A lost response can mean the upload succeeded. The caller verifies the bytes.
                if name in self.list_attachments():
                    return


def sync(remote: ReleaseAssets, mirror: ReleaseMirror) -> None:
    # Read the live channel even on reruns of older builds.
    assets = remote.assets()
    publication = verified_publication(remote.get("ota.json"), remote.get("ota.json.sig"), remote.get("latest.json"))
    remote.mirror = mirror
    ensure_mirror_dependencies(remote, assets, publication)
    mirror.publish_alias("latest.json", publication.updater)
    mirror.publish_alias("ota.json.sig", publication.signature)
    mirror.publish_alias("ota.json", publication.body)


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
