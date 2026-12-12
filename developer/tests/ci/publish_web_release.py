"""Validate a frozen Web release. Only --publish may promote an existing draft."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tempfile
import zipfile

REPO = "sallowayma-git/IELTS-practice"


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def gh(*args):
    return subprocess.check_output(["gh", *args])


def api(path):
    return json.loads(gh("api", f"repos/{REPO}/{path}"))


def web_version(tag):
    require(re.fullmatch(r"v(?:0|[1-9][0-9]*)(?:\.(?:0|[1-9][0-9]*)){2,3}", tag),
            "Expected Web tag vX.Y.Z or vX.Y.Z.N")
    return tag[1:]


def names(tag):
    return f"ielts-practice-{web_version(tag)}.zip", f"release-verification-{tag}.json"


def blob(body):
    return hashlib.sha1(f"blob {len(body)}\0".encode() + body).hexdigest()


def verify_files(tag, directory, commit):
    archive, report = names(tag)
    checksums = (directory / "SHA256SUMS").read_text(encoding="utf-8").splitlines()
    expected = []
    for name in (archive, report):
        with (directory / name).open("rb") as payload:
            expected.append(hashlib.file_digest(payload, "sha256").hexdigest() + "  " + name)
    require(sorted(checksums) == sorted(expected), "Web asset hashes or names differ")
    data = json.loads((directory / report).read_bytes())
    dist = data["distribution"]
    require(data["tag"] == tag and data["applicationVersion"] == web_version(tag)
            and data["stage"] == "accepted-pre-publication", "Unaccepted Web version")
    require(all(data[key]["status"] == "pass" for key in
                ("distribution", "sourceValidation", "candidateValidation")), "Web validation failed")
    require(dist["candidateSha"] == commit == data["candidateValidation"]["candidateSha"],
            "Tested Web commit differs from signed tag")
    require(dist["runtimeArchive"]["name"] == archive
            and dist["runtimeArchive"]["sha256"] == expected[0][:64], "ZIP differs from tested build")
    runtime = {entry["path"]: entry for entry in data["manifest"] if entry["role"] == "runtime"}
    tree = api(f"git/trees/{commit}?recursive=1")
    blobs = {item["path"]: item["sha"] for item in tree["tree"] if item["type"] == "blob"}
    require(not tree["truncated"] and len(blobs) == len(data["manifest"])
            and blobs == {item["path"]: item["gitBlob"] for item in data["manifest"]},
            "Report differs from signed Web tree")
    with zipfile.ZipFile(directory / archive) as package:
        files = [item.filename for item in package.infolist() if not item.is_dir()]
        require("index.html" in runtime and len(runtime) == dist["runtimeFileCount"]
                and sorted(runtime) == sorted(files), "Unexpected Web runtime inventory")
        for path, entry in runtime.items():
            contents = package.read(path)
            require(hashlib.sha256(contents).hexdigest() == entry["sha256"],
                    f"Unexpected Web runtime bytes in {path}")
            # Git archive may export text with CRLF on Windows.
            require(blobs[path] in (blob(contents), blob(contents.replace(b"\r\n", b"\n"))),
                    f"Runtime file differs from the signed Web tree at {path}")
    print(f"Verified {tag} at {commit} with {len(runtime)} runtime files")


def signed_target(tag):
    web_version(tag)
    ref = api(f"git/ref/tags/{tag}")["object"]
    require(ref["type"] == "tag", "Expected signed annotated Web tag")
    signed = api("git/tags/" + ref["sha"])
    target = signed["object"]
    require(signed["tag"] == tag and signed["verification"]["verified"] and target["type"] == "commit",
            "Web tag signature or target invalid")
    require(target["sha"] == api("git/ref/heads/release")["object"]["sha"],
            "Web tag must point to the frozen release branch tip")
    return target["sha"]


def release_state(tag, *, published=False):
    release = json.loads(gh("release", "view", tag, "--repo", REPO, "--json",
                            "databaseId,tagName,isDraft,isPrerelease,name,assets,body"))
    require(release["isDraft"] == (not published) and release["tagName"] == tag and release["body"].strip(),
            "Unexpected Atlas release state, tag or notes")
    if published:
        require(not release["isPrerelease"] and release["name"] == f"IELTS Atlas {tag}",
                "Expected a stable Atlas publication")
    assets = release["assets"]
    require(sorted(item["name"] for item in assets) == sorted((*names(tag), "SHA256SUMS")),
            "Expected the Atlas ZIP, report and SHA256SUMS only")
    require(all(item["state"] == "uploaded" and item["size"] > 0 for item in assets),
            "Incomplete Atlas upload")
    # Download counters can change while the job checks the assets.
    inventory = sorted((item["name"], item["id"], item["size"], item["digest"]) for item in assets)
    return release["databaseId"], release["body"], inventory


def desktop_latest():
    tag = api("releases/latest")["tag_name"]
    require(re.fullmatch(r"evo-v[0-9]+\.[0-9]+\.[0-9]+", tag),
            "Latest must belong to IELTS EVO. Run Restore IELTS EVO Latest.")
    return tag


def publish(tag):
    commit = signed_target(tag)
    latest = desktop_latest()
    frozen = release_state(tag)
    with tempfile.TemporaryDirectory() as directory:
        gh("release", "download", tag, "--repo", REPO, "--dir", directory)
        verify_files(tag, Path(directory), commit)
    require(release_state(tag) == frozen and signed_target(tag) == commit, "Atlas draft or tag changed")
    require(desktop_latest() == latest, "Latest changed during verification")
    gh("release", "edit", tag, "--repo", REPO, "--tag", tag, "--verify-tag", "--draft=false",
       "--prerelease=false", "--latest=false", "--title", f"IELTS Atlas {tag}")
    require(release_state(tag, published=True) == frozen, "Published Atlas notes or assets changed")
    require(desktop_latest() == latest, "Latest changed during Atlas publication")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("tag")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--check", type=Path, help="Read-only verification of downloaded files")
    mode.add_argument("--publish", action="store_true")
    args = parser.parse_args()
    if args.publish:
        publish(args.tag)
    else:
        verify_files(args.tag, args.check, signed_target(args.tag))
