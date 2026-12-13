"""Optional replica of the signed GitHub channel in a public GitCode Release."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import tempfile
import time
from pathlib import Path
from urllib.error import URLError
from urllib.parse import quote, urlsplit
from urllib.request import Request, urlopen

from ota_channel import OTA_CHANNEL, ROOT, SAFE_NAME, add_mirror_source
from ota_channel_publish import ReleaseAssets, ensure_mirror_dependencies, verified_publication
from release_mirror import Fingerprint


def template(repository: str) -> str:
    parts = repository.split("/")
    if len(parts) != 2 or not all(SAFE_NAME.fullmatch(part) for part in parts):
        raise ValueError("OTA_GITCODE_REPOSITORY must be owner/repo")
    return f"https://gitcode.com/{repository}/releases/download/{OTA_CHANNEL}/{{file}}"


class GitCodeMirror:
    def __init__(self, repository: str, token: str):
        self.public = template(repository)
        self.api = f"https://api.gitcode.com/api/v5/repos/{repository}/releases"
        if not token:
            raise ValueError("missing OTA_GITCODE_TOKEN")
        self.token = token
        release = self.request(f"tags/{OTA_CHANNEL}")
        if release["tag_name"] != OTA_CHANNEL:
            raise ValueError("unexpected GitCode release")
        self.assets = {a["name"]: a for a in release["assets"] if a.get("type") == "attach"}

    def request(self, route: str, method: str = "GET"):
        request = Request(f"{self.api}/{route}", method=method)
        request.add_unredirected_header("Authorization", f"Bearer {self.token}")
        with urlopen(request, timeout=30) as response:
            if method == "GET":
                return json.load(response)

    def upload(self, name: str, path: Path) -> None:
        target = self.request(f"{OTA_CHANNEL}/upload_url?file_name={quote(name)}")
        if urlsplit(target["url"]).scheme != "https":
            raise ValueError("expected an HTTPS upload URL")
        headers = {**target["headers"], "Content-Length": str(path.stat().st_size)}
        with path.open("rb") as stream:
            request = Request(target["url"], data=stream, headers=headers, method="PUT")
            with urlopen(request, timeout=180) as response:
                response.read()

    def verify_public(self, name: str, expected: Fingerprint) -> None:
        # Check exactly what the unauthenticated desktop client receives.
        for delay in (0, 2, 5):
            time.sleep(delay)
            try:
                with urlopen(self.public.replace("{file}", name), timeout=90) as response:
                    if hashlib.file_digest(response, "sha256").hexdigest() == expected.sha256:
                        return
            except (URLError, TimeoutError):
                pass
        raise ValueError(f"GitCode anonymous download failed verification for {name}")

    def ensure(self, name: str, expected: Fingerprint, source, *, mutable: bool = False) -> None:
        asset = self.assets.get(name)
        if asset and asset.get("digest") == f"sha256:{expected.sha256}":
            self.verify_public(name, expected)
            return
        if asset and not mutable:
            raise ValueError(f"refusing to replace immutable GitCode asset {name}")
        with tempfile.TemporaryDirectory() as directory:
            path = source(Path(directory) / name)
            if Fingerprint.file(path) != expected:
                raise ValueError(f"unexpected source bytes for {name}")
            if asset:
                self.request(f"{OTA_CHANNEL}/attach_files/{int(asset['id'])}", "DELETE")
            self.upload(name, path)
        self.verify_public(name, expected)

    def publish_alias(self, name: str, data: bytes) -> None:
        def write(path: Path) -> Path:
            path.write_bytes(data)
            return path

        self.ensure(name, Fingerprint(len(data), hashlib.sha256(data).hexdigest()), write, mutable=True)


def sync(remote: ReleaseAssets, mirror: GitCodeMirror) -> None:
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
    args = parser.parse_args()
    repository = os.environ["OTA_GITCODE_REPOSITORY"]
    if args.action == "bake":
        add_mirror_source(ROOT / "src-tauri/ota/sources.json", template(repository), "GitCode", source_id="gitcode")
    else:
        mirror = GitCodeMirror(repository, os.environ.get("OTA_GITCODE_TOKEN", ""))
        sync(ReleaseAssets(OTA_CHANNEL), mirror)
