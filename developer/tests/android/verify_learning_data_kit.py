#!/usr/bin/env python3
"""Verify downloaded kit/raw bytes and replay the acceptance gate without a device."""
import argparse
from pathlib import Path
import subprocess
import sys

from build_info import sha256
from create_learning_data_kit import verify_index
from verify_vocabulary import read, require


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--kit", type=Path, required=True)
    parser.add_argument("--raw-root", type=Path, required=True)
    parser.add_argument("--expected-source", required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    expected = {}
    for line in (args.kit / "SHA256SUMS").read_text().splitlines():
        digest, name = line.split("  ", 1)
        require(name not in expected and Path(name).name == name, "Invalid kit checksum path")
        expected[name] = digest
    require(set(expected) == {p.name for p in args.kit.iterdir() if p.is_file() and p.name != "SHA256SUMS"}, "Unindexed or missing kit file")
    require(all(sha256(args.kit / name) == digest for name, digest in expected.items()), "Downloaded kit checksum differs")
    metadata = read(args.kit / "build-info.json")
    require(metadata["source_commit"] == args.expected_source and sha256(args.kit / "app-debug.apk") == metadata["apk_sha256"]
            and sha256(args.kit / "app-debug-androidTest.apk") == metadata["test_apk_sha256"], "Kit source or APK pair differs")
    verify_index(args.raw_root, read(args.kit / "raw-evidence-index.json"))
    command = [sys.executable, str(Path(__file__).with_name("verify_learning_data.py"))]
    for flag, directory in (("build-root", "build"), ("device-reports", "device"), ("dictation-reports", "dictation"),
                             ("statistics-reports", "statistics"), ("learning-data-reports", "learning-data"),
                             ("upgrade-reports", "upgrade"), ("compatibility-reports", "compatibility")):
        command += ["--" + flag, str(args.raw_root / (directory + "-artifacts"))]
    command += ["--expected-source", args.expected_source, "--output", str(args.output)]
    subprocess.run(command, check=True)
    require(read(args.output) == read(args.kit / "verification.json"), "Recomputed raw-evidence report differs from the kit")
    print("Downloaded APK pair, every raw evidence byte and independently recomputed report match")


if __name__ == "__main__": main()
