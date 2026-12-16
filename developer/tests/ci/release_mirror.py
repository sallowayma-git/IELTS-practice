"""Verify the objects that an OTA mirror serves for the current destination."""
from __future__ import annotations

import base64
import hashlib
import json
import os
import re
import subprocess
import tempfile
from dataclasses import dataclass
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import urlsplit
from urllib.request import Request, urlopen

from ota_channel import OTA_CHANNEL


def decoded(data: str | bytes) -> bytes:
    return base64.b64decode(data.strip(), validate=True)


def verify_file_signature(payload: Path, signature: str | bytes) -> None:
    with tempfile.TemporaryDirectory() as temporary:
        sig, pub = (Path(temporary) / name for name in ("payload.minisig", "updater.pub"))
        sig.write_bytes(decoded(signature))
        pub.write_bytes(decoded(os.environ.get("TAURI_UPDATER_PUBKEY", "")))
        subprocess.run(["minisign", "-V", "-H", "-q", "-m", str(payload), "-x", str(sig), "-p", str(pub)], check=True)


@dataclass(frozen=True)
class Fingerprint:
    size: int
    sha256: str

    @classmethod
    def file(cls, path: Path) -> Fingerprint:
        with path.open("rb") as stream:
            return cls(path.stat().st_size, hashlib.file_digest(stream, "sha256").hexdigest())


class Mirror:
    installer_workers = 1  # The object store participates in the serialized publication transaction.

    def __init__(self, bucket: str, prefix: str, endpoint: str, template: str):
        self.bucket = bucket
        self.prefix = prefix.strip("/") or OTA_CHANNEL
        self.endpoint = ["--endpoint-url", endpoint] if endpoint else []
        self.template = template
        if template:
            parsed = urlsplit(template)
            if (parsed.scheme != "https" or not parsed.hostname or parsed.username or parsed.password
                    or template.count("{file}") != 1 or "{file}" not in parsed.path or "{url}" in template):
                raise ValueError("OTA_MIRROR_TEMPLATE must be an HTTPS URL with one {file} path placeholder")
        self.checked = {}

    @classmethod
    def configured(cls) -> Mirror | None:
        bucket = os.environ.get("OTA_MIRROR_BUCKET")
        if not bucket:
            return None
        return cls(bucket, os.environ.get("OTA_MIRROR_PREFIX", ""), os.environ.get("OTA_MIRROR_ENDPOINT", ""),
                   os.environ.get("OTA_MIRROR_TEMPLATE", ""))

    def key(self, name: str) -> str:
        return f"{self.prefix}/{name}"

    def stored(self, name: str, *, mutable: bool) -> Fingerprint | None:
        result = subprocess.run([
            "aws", "s3api", "head-object", "--bucket", self.bucket, "--key", self.key(name), *self.endpoint,
        ], capture_output=True, text=True)
        if result.returncode:
            if re.search(r"\((?:404|NotFound|NoSuchKey)\)", result.stderr):
                return None
            result.check_returncode()
        metadata = json.loads(result.stdout)
        sha256 = metadata.get("Metadata", {}).get("sha256")
        if not sha256 and not mutable:
            # Older mirror uploads lack checksum metadata. Check their actual bytes before reuse.
            with tempfile.TemporaryDirectory() as temporary:
                path = Path(temporary) / name
                subprocess.run([
                    "aws", "s3api", "get-object", "--bucket", self.bucket, "--key", self.key(name),
                    *self.endpoint, str(path),
                ], check=True, stdout=subprocess.DEVNULL)
                return Fingerprint.file(path)
        return Fingerprint(metadata["ContentLength"], sha256 or "")

    def served(self, name: str, expected: Fingerprint, *, mutable: bool) -> bool:
        if not self.template:
            return True
        url = self.template.replace("{file}", name)
        headers = {"Accept-Encoding": "identity"}
        if mutable:
            headers["Cache-Control"] = "no-cache"
        try:
            if not mutable:
                with urlopen(Request(url, headers=headers, method="HEAD"), timeout=30) as response:
                    sha256 = response.headers.get("x-amz-meta-sha256") or response.headers.get("x-cos-meta-sha256") or response.headers.get("x-oss-meta-sha256")
                    if sha256:
                        return sha256 == expected.sha256 and response.headers.get("Content-Length") == str(expected.size)
            with urlopen(Request(url, headers=headers), timeout=60) as response:
                size = 0
                digest = hashlib.sha256()
                while chunk := response.read(1024 * 1024):
                    size += len(chunk)
                    if size > expected.size:
                        return False
                    digest.update(chunk)
                return Fingerprint(size, digest.hexdigest()) == expected
        except HTTPError as error:
            if error.code == 404:
                return False
            raise

    def ensure(self, name: str, expected: Fingerprint, source, *, mutable: bool = False) -> None:
        if self.checked.get(name) == expected:
            return
        stored = self.stored(name, mutable=mutable)
        if stored != expected:
            if stored is not None and not mutable:
                raise ValueError(f"immutable mirror object {name} differs from the verified bytes")
            with tempfile.TemporaryDirectory() as temporary:
                path = source(Path(temporary) / name)
                if Fingerprint.file(path) != expected:
                    raise ValueError(f"source bytes differ for mirror object {name}")
                args = [
                    "aws", "s3", "cp", str(path), f"s3://{self.bucket}/{self.key(name)}", "--only-show-errors",
                    "--metadata", f"sha256={expected.sha256}", *self.endpoint,
                ]
                if mutable:
                    args.extend(["--cache-control", "no-cache"])
                subprocess.run(args, check=True)
            if self.stored(name, mutable=mutable) != expected:
                raise ValueError(f"mirror object {name} does not match the uploaded bytes")
        if not self.served(name, expected, mutable=mutable):
            raise ValueError(f"public mirror URL does not serve the expected bytes for {name}")
        self.checked[name] = expected

    def ensure_bytes(self, name: str, data: bytes, *, mutable: bool = False) -> None:
        def source(path: Path) -> Path:
            path.write_bytes(data)
            return path

        self.ensure(name, Fingerprint(len(data), hashlib.sha256(data).hexdigest()), source, mutable=mutable)
