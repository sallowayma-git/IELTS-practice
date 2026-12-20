#!/usr/bin/env python3
"""Package the trusted preview and standalone manual-tablet evidence tools."""
import argparse
import json
from pathlib import Path
import shutil

from build_info import sha256
from collect_physical_evidence import validate_build


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apk", type=Path, required=True)
    parser.add_argument("--build-info", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    metadata = json.loads(args.build_info.read_text(encoding="utf-8"))
    validate_build(args.apk, metadata)
    args.output.mkdir(parents=True, exist_ok=False)
    scripts = Path(__file__).resolve().parent
    for source, name in [(args.apk, "app-debug.apk"), (args.build_info, "build-info.json"),
                         (scripts / "collect_physical_evidence.py", "collect_physical_evidence.py"),
                         (scripts / "build_info.py", "build_info.py"),
                         (scripts / "reports/p2-04/MANUAL_TABLET.md", "MANUAL_TABLET.md"),
                         (scripts / "reports/p2-04/manual-results.template.json", "manual-results.template.json")]:
        shutil.copyfile(source, args.output / name)
    (args.output / "README.md").write_text(
        "# P2-04 physical tablet acceptance kit\n\n"
        f"Source: `{metadata['source_commit']}`\n\n"
        f"CI: {metadata['ci_run']}\n\n"
        f"Application APK SHA-256: `{metadata['apk_sha256']}`\n\n"
        f"Preview certificate SHA-256: `{metadata['certificate_sha256']}`\n\n"
        "Read MANUAL_TABLET.md before installing or measuring. Keep these files together; "
        "the Python collector imports build_info.py. Run the collector from this folder "
        "with Python 3.12+, Android platform-tools, Build Tools 37.0.0 and JDK 17.\n\n"
        "Test one physical Android tablet in portrait and landscape. Fill a copy of "
        "manual-results.template.json and return it with the collector output. All "
        "manual results initially remain pending. The kit contains no instrumentation APK.\n",
        encoding="utf-8")
    sums = "".join(f"{sha256(path)}  {path.name}\n" for path in sorted(args.output.iterdir()))
    (args.output / "SHA256SUMS").write_text(sums, encoding="utf-8")
    print(f"Created tablet kit for {metadata['source_commit']}: {args.output}")


if __name__ == "__main__":
    main()
