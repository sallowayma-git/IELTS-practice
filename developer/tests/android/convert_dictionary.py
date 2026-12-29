"""Build/verify the pinned offline dictionary without runtime downloads."""
import argparse
import csv
from contextlib import closing
import gzip
import hashlib
import io
import json
from pathlib import Path
import sqlite3
import tempfile
import unicodedata

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
SOURCE = HERE / "upstream/dictionary/ecdict.csv.gz"
ASSETS = ROOT / "apps/android/app/src/main/assets/dictionary"
COMMIT = "39cfb9672c0906b63569e0453c2e6abfb9ab182a"
SOURCE_SHA256 = "d1ecbdf9ee2b920afb6f430ca6b6bb9f559588cf0dff86e04bd255f9390843cc"
SOURCE_BYTES = 66009548
SOURCE_ROWS = 770611
COLUMNS = ("word", "phonetic", "definition", "translation", "pos", "collins", "oxford", "tag", "bnc", "frq", "exchange", "detail", "audio")


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def normalize(word):
    return unicodedata.normalize("NFC", word).strip().lower()


def source_rows(data, pinned=True):
    if pinned and (len(data) != SOURCE_BYTES or sha256(data) != SOURCE_SHA256):
        raise ValueError("Dictionary source differs from the approved original")
    reader = csv.DictReader(io.StringIO(data.decode("utf-8-sig"), newline=""))
    if tuple(reader.fieldnames or ()) != COLUMNS:
        raise ValueError("Unexpected dictionary source columns")
    for row in reader:
        if None in row or any(value is None for value in row.values()):
            raise ValueError("Malformed dictionary row")
        if not normalize(row["word"]) or not (row["definition"].strip() or row["translation"].strip()):
            raise ValueError("Empty dictionary word/definitions")
        yield row


def aliases(key, exchange):
    for field in exchange.split("/"):
        kind, separator, forms = field.partition(":")
        if not separator or kind not in {"0", "p", "d", "i", "3", "r", "t", "s"}:
            continue
        for form in forms.split(","):
            other = normalize(form)
            if other and other != key:
                yield (key, other) if kind == "0" else (other, key)


def digest_rows(connection, table):
    digest = hashlib.sha256()
    for row in connection.execute(f"SELECT * FROM {table} ORDER BY 1, 2"):
        digest.update((json.dumps(row, ensure_ascii=False, separators=(",", ":")) + "\n").encode("utf-8"))
    return digest.hexdigest()


def populate(path, rows):
    counts = dict(rows=0, withChinese=0, withEnglish=0, withPhonetic=0)
    with closing(sqlite3.connect(path)) as db:
        db.executescript("""
            PRAGMA page_size=4096;
            PRAGMA user_version=1;
            CREATE TABLE entries (key TEXT PRIMARY KEY NOT NULL, word TEXT NOT NULL,
                phonetic TEXT NOT NULL, definition TEXT NOT NULL, translation TEXT NOT NULL,
                exchange TEXT NOT NULL) WITHOUT ROWID;
            CREATE TABLE aliases (form TEXT NOT NULL, target TEXT NOT NULL,
                PRIMARY KEY(form,target)) WITHOUT ROWID;
        """)
        for row in rows:
            key = normalize(row["word"])
            db.execute("INSERT INTO entries VALUES (?,?,?,?,?,?)", (key, row["word"], row["phonetic"],
                       row["definition"], row["translation"], row["exchange"]))
            db.executemany("INSERT OR IGNORE INTO aliases VALUES (?,?)", aliases(key, row["exchange"]))
            counts["rows"] += 1
            counts["withChinese"] += bool(row["translation"].strip())
            counts["withEnglish"] += bool(row["definition"].strip())
            counts["withPhonetic"] += bool(row["phonetic"].strip())
        counts["unavailableAliasTargets"] = db.execute("SELECT COUNT(*) FROM aliases WHERE target NOT IN (SELECT key FROM entries)").fetchone()[0]
        db.execute("DELETE FROM aliases WHERE target NOT IN (SELECT key FROM entries)")
        counts["aliases"] = db.execute("SELECT COUNT(*) FROM aliases").fetchone()[0]
        counts["entriesSha256"] = digest_rows(db, "entries")
        counts["aliasesSha256"] = digest_rows(db, "aliases")
        db.commit()
        db.execute("VACUUM")
    return counts


def compress(data):
    output = io.BytesIO()
    with gzip.GzipFile(filename="", mode="wb", fileobj=output, mtime=0, compresslevel=9) as file:
        file.write(data)
    return output.getvalue()


def build(check=False):
    data = gzip.decompress(SOURCE.read_bytes())
    with tempfile.TemporaryDirectory(prefix="evo-dictionary-") as directory:
        path = Path(directory) / "dictionary.db"
        counts = populate(path, source_rows(data))
        if counts["rows"] != SOURCE_ROWS:
            raise ValueError("Incorrect dictionary inventory")
        if check:
            inventory = json.loads((ASSETS / "inventory.json").read_text(encoding="utf-8"))
            packed = (ASSETS / "ecdict.db.gz").read_bytes()
            binary = gzip.decompress(packed)
            expected = dict(sourceCommit=COMMIT, sourceSha256=SOURCE_SHA256, sourceBytes=SOURCE_BYTES,
                            schemaVersion=1, **counts)
            if any(inventory.get(key) != value for key, value in expected.items()):
                raise ValueError("Generated dictionary inventory does not match original source")
            if inventory["databaseSha256"] != sha256(binary) or inventory["databaseBytes"] != len(binary) or inventory["compressedSha256"] != sha256(packed):
                raise ValueError("Generated dictionary resource changed")
            candidate = Path(directory) / "candidate.db"
            candidate.write_bytes(binary)
            with closing(sqlite3.connect(f"file:{candidate.as_posix()}?mode=ro", uri=True)) as db:
                if db.execute("PRAGMA integrity_check").fetchone()[0] != "ok" or db.execute("PRAGMA user_version").fetchone()[0] != 1:
                    raise ValueError("Invalid dictionary database")
                for table in ("entries", "aliases"):
                    if digest_rows(db, table) != counts[f"{table}Sha256"]:
                        raise ValueError("Dictionary content differs from source conversion")
            return inventory
        binary = path.read_bytes()
        packed = compress(binary)
        inventory = dict(schemaVersion=1, sourceRepository="skywind3000/ECDICT", sourceCommit=COMMIT,
                         sourcePath="ecdict.csv", sourceSha256=SOURCE_SHA256, sourceBytes=SOURCE_BYTES,
                         license="MIT", databaseSha256=sha256(binary), databaseBytes=len(binary),
                         compressedSha256=sha256(packed), sqliteVersion=sqlite3.sqlite_version, **counts)
        ASSETS.mkdir(parents=True, exist_ok=True)
        (ASSETS / "ecdict.db.gz").write_bytes(packed)
        (ASSETS / "inventory.json").write_text(json.dumps(inventory, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
        return inventory


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    print(json.dumps(build(args.check), indent=2))
