"""Explicit P4-06 inventory and compatibility paths, independent of app versions."""
import json
from pathlib import Path

from backup_compatibility import STATISTICS_TABLE_CATEGORIES
from upgrade_support import baselines

ROOT = Path(__file__).resolve().parents[3]
CONTRACT = json.loads(Path(__file__).with_name("learning-data-compatibility.json").read_text(encoding="utf-8"))
MATRIX = CONTRACT["matrix"]
UPGRADE_BASELINES = tuple(MATRIX["upgrade"])
EXPORT_BASELINES = tuple(MATRIX["forward_import"])
REJECTION_BASELINES = tuple(MATRIX["reject_format6"])
COMPATIBLE_BASELINES = tuple(MATRIX["accept_format6"])
RECEIVER_BASELINES = REJECTION_BASELINES + COMPATIBLE_BASELINES


def validate_inventory(contract=CONTRACT):
    schema = json.loads((ROOT / "apps/android/app/schemas/org.ielts.evo.android.data.EvoDatabase/7.json").read_text())["database"]
    expected = {e["tableName"]: [f["columnName"] for f in e["fields"]] for e in schema["entities"]}
    actual = {row["table"]: row["columns"] for row in contract["tables"]}
    if len(contract["tables"]) != 14 or actual != expected:
        raise ValueError("Inventory must include every schema-7 table and column exactly once")
    if {r["table"]: r["category"] for r in contract["tables"]} != STATISTICS_TABLE_CATEGORIES:
        raise ValueError("Inventory archive categories differ")
    if contract["supported_backup_pairs"] != [[v, v + 1] for v in range(1, 7)]:
        raise ValueError("Supported backup/database pairs changed")
    registry = baselines()["baselines"]
    for key, count in (("upgrade", 13), ("forward_import", 9), ("reject_format6", 7), ("accept_format6", 1)):
        names = contract["matrix"][key]
        if len(names) != count or len(set(names)) != count or not set(names) <= set(registry):
            raise ValueError("Incomplete or duplicate compatibility matrix: " + key)
    if set(contract["matrix"]["reject_format6"]) & set(contract["matrix"]["accept_format6"]):
        raise ValueError("A receiver cannot both accept and reject format 6")
    return contract


def receiver_accepts(baseline, format_version, database_version):
    """P4-06 is specifically a format-6 donor; never infer this from versionCode."""
    if (format_version, database_version) != (6, 7) or baseline not in RECEIVER_BASELINES:
        raise ValueError("Unregistered P4-06 receiver or donor format")
    return baseline in COMPATIBLE_BASELINES
