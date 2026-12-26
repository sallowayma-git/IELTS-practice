#!/usr/bin/env python3
"""Recheck retained private HONOR evidence locally; publish aggregate results only."""
import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import sys

ANDROID = Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ANDROID))
from upgrade_support import database_snapshot, compare_snapshots, snapshot_summary
from backup_compatibility import verify_export
from run_recovery_guide_checks import APK, GUIDE
from build_info import sha256


def read(path):
    return json.loads(path.read_text(encoding='utf-8'))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--private-root',type=Path,required=True,help='Retained P3-05 HONOR session directory')
    parser.add_argument('--output',type=Path,required=True)
    args = parser.parse_args()
    root = args.private_root
    report_path = ANDROID / 'reports/p3-05/physical/verification.json'
    report = read(report_path)
    baseline = read(root / 'baseline.json')
    assert report['passed'] and report['build']==baseline['build']
    assert report['build']['apk_sha256']==APK
    assert report['guide_sha256']==baseline['guide_sha256']==sha256(GUIDE)
    before = database_snapshot(root / 'private/before')
    assert snapshot_summary(before)==report['baseline']
    comparisons = {}
    for name in ('after-export','after-cancel','after-restore','restart'):
        actual = database_snapshot(root / 'private' / name)
        assert actual==read(root / 'private' / name / 'rows.json')
        comparisons[name]=compare_snapshots(before,actual)
    assert comparisons==report['comparisons']
    archive = root / 'private/stable-export.zip'
    backup = verify_export(archive,before,baseline['build'])
    verify_export(archive,database_snapshot(root / 'private/restart'),baseline['build'])
    assert backup['archive_sha256']==report['backup']['archive_sha256']
    assert backup['manifest']['counts']==report['backup']['counts']
    for name in ('preserve','export','cancel','restore'):
        assert read(root / (name+'.json'))['passed']
    ui = read(root / 'private/reopened/ui-report.json')
    assert ui['passed'] and len(ui['checks'])==6 and all(x['passed'] for x in ui['checks'])
    assert ui['checks']==report['ui_checks'] and ui['after_ui']==report['after_ui']
    assert sha256(root / 'private/reopened/installed.apk')==APK
    result = {'passed':True,'rechecked_at':datetime.now(timezone.utc).isoformat(),
              'original_exercise_recorded_at':report['recorded_at'],
              'operation':'Read-only verification of retained private files; no device interaction or new UI exercise',
              'source_report':'developer/tests/android/reports/p3-05/physical/verification.json',
              'source_report_sha256':sha256(report_path),'apk_sha256':APK,'guide_sha256':sha256(GUIDE),
              'counts':report['backup']['counts'],'exact_comparisons':list(comparisons),
              'retained_ui_checks':6,'all_four_table_columns_and_preferences_preserved':True}
    args.output.parent.mkdir(parents=True,exist_ok=True)
    args.output.write_text(json.dumps(result,indent=2)+'\n',encoding='utf-8')
    print(json.dumps(result))


if __name__=='__main__':
    main()
