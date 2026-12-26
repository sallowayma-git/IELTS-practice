#!/usr/bin/env python3
"""Recheck retained main regression or original-stable guide evidence without modifying its bytes."""
import argparse
from datetime import datetime, timezone
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
from unittest.mock import patch
import xml.etree.ElementTree as ET
import zipfile

ANDROID = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ANDROID))
import verify_recovery_guide_evidence as recovery
from build_info import apk_integrity, sha256
from create_beta_kit import DEVICE_COUNTS
from run_device_checks import instrumentation_passed
from run_recovery_guide_checks import APK, TEST_APK, GUIDE

spec = importlib.util.spec_from_file_location('stable_verifier', ANDROID / 'reports/p3-04/verify_evidence.py')
stable = importlib.util.module_from_spec(spec)
spec.loader.exec_module(stable)
REPO = 'k-undurkhaan-2/EVO-in-Android'


def read(path):
    return json.loads(path.read_text(encoding='utf-8-sig'))


def gh(*args):
    return json.loads(subprocess.check_output(['gh', *args], encoding='utf-8'))


def workflow(run, source):
    result = gh('run', 'view', str(run), '--repo', REPO, '--json',
                'status,conclusion,headSha,event,jobs,attempt,url,createdAt')
    assert (result['status'], result['conclusion'], result['headSha']) == ('completed', 'success', source)
    return result


def archives(root, run, source, created):
    """Use the live complete artifact inventory, including superseded attempts."""
    artifacts = gh('api', f'repos/{REPO}/actions/runs/{run}/artifacts?per_page=100')
    assert artifacts['total_count'] == len(artifacts['artifacts']) < 100
    items = artifacts['artifacts']
    latest = {}
    for item in items:
        name = item['name']
        if name not in latest or (item['created_at'], item['id']) > (latest[name]['created_at'], latest[name]['id']):
            latest[name] = item
    verified = []
    for item in items:
        assert not item['expired']
        assert (item['workflow_run']['id'], item['workflow_run']['head_sha']) == (run, source)
        historical = item['id'] != latest[item['name']]['id']
        path = root / '.downloads' / (f"history/{item['id']}-{item['name']}.zip" if historical else item['name'] + '.zip')
        assert item['digest'] == 'sha256:' + sha256(path)
        if not historical:
            with zipfile.ZipFile(path) as archive:
                for entry in archive.infolist():
                    if not entry.is_dir():
                        target = root / item['name'] / entry.filename
                        assert target.resolve().is_relative_to((root / item['name']).resolve())
                        assert target.read_bytes() == archive.read(entry)
        expiry = datetime.fromisoformat(item['expires_at'].replace('Z', '+00:00'))
        start = datetime.fromisoformat(created.replace('Z', '+00:00'))
        assert (expiry - start).total_seconds() >= 90 * 86400
        verified.append({**{key:item[key] for key in ('name', 'id', 'digest', 'created_at', 'expires_at')},
                         'superseded':historical})
    return verified, set(latest)


def regression(args, run):
    root = args.artifacts
    expected_jobs = {'build'} | {'device (' + key.split('/')[0].removeprefix('android-device-').replace('-', ', ', 1) + ')'
                                for key in DEVICE_COUNTS}
    skipped = {'upgrade', 'backup-compatibility', 'package'}
    assert run['event'] in ('push', 'pull_request')
    assert len(run['jobs']) == len(expected_jobs) + len(skipped)
    assert {job['name'] for job in run['jobs'] if job['conclusion'] == 'success'} == expected_jobs
    assert {job['name'] for job in run['jobs'] if job['conclusion'] == 'skipped'} == skipped
    metadata = read(root / 'android-build/reports/build-info.json')
    assert (metadata['source_commit'], metadata['ci_run']) == (args.source, run['url'])
    app = root / 'android-build/outputs/apk/debug/app-debug.apk'
    test = root / 'android-build/outputs/apk/androidTest/debug/app-debug-androidTest.apk'
    # The accepted original distribution is the identity boundary for evidence reuse.
    assert sha256(app) == APK and sha256(test) == TEST_APK
    stable.validate_target(app, metadata, 6, test)
    assert all(metadata[key] == value for key, value in apk_integrity(app).items())
    build_attempt = int(metadata['run_attempt'])
    assert 1 <= build_attempt <= run['attempt']
    jobs = gh('api', f'repos/{REPO}/actions/runs/{args.run}/attempts/{build_attempt}/jobs?per_page=100')['jobs']
    builds = [job for job in jobs if job['name'] == 'build']
    assert len(builds) == 1 and builds[0]['conclusion'] == 'success' and builds[0]['head_sha'] == args.source
    log = subprocess.check_output(['gh','api',f"repos/{REPO}/actions/jobs/{builds[0]['id']}/logs"], encoding='utf-8')
    python_tests = stable.verify_python_tests(log, args.expected_python_tests)
    totals = dict.fromkeys(('tests','failures','errors','skipped'), 0)
    for path in (root / 'android-build/test-results/testDebugUnitTest').glob('TEST-*.xml'):
        suite = ET.parse(path).getroot()
        for key in totals:
            totals[key] += int(suite.get(key, 0))
    assert totals == {'tests':39,'failures':0,'errors':0,'skipped':0}
    lint = ET.parse(root / 'android-build/reports/lint-results-debug.xml').getroot()
    errors = sum(x.get('severity') in ('Error','Fatal') for x in lint.findall('issue'))
    warnings = sum(x.get('severity') == 'Warning' for x in lint.findall('issue'))
    assert errors == 0
    reports = []
    for name, expected in DEVICE_COUNTS.items():
        artifact, profile = name.split('/', 1)
        folder = root / artifact / 'device-reports' / profile
        report = read(folder / 'device-report.json')
        assert report['passed'] and report['device_kind'] == 'emulator'
        assert report['build'] == metadata and report['apk_sha256'] == APK and report['test_apk_sha256'] == TEST_APK
        assert all(check['passed'] for check in report['checks'])
        tests = interruptions = 0
        for check in report['checks']:
            if 'expected_tests' in check:
                assert check['completed_tests'] == check['expected_tests']
                assert instrumentation_passed((folder / (check['name'] + '.txt')).read_text(encoding='utf-8'), check['expected_tests'])
                tests += check['expected_tests']
            if check.get('intentionally_interrupted'):
                assert check['checkpoint_observed'] and check['process_stopped'] and not check['junit_pass']
                interrupted = (folder / check['name'].replace('-interruption','-interrupted.txt')).read_text(encoding='utf-8')
                assert interrupted.strip() and 'OK (' not in interrupted and 'INSTRUMENTATION_STATUS_CODE: 0' not in interrupted
                interruptions += 1
        assert tests == expected
        reports.append({'profile':name,'tests':tests,'observed_interruptions':interruptions})
    assert sum(x['tests'] for x in reports) == 219 and sum(x['observed_interruptions'] for x in reports) == 6
    expected_artifacts = {key.split('/')[0] for key in DEVICE_COUNTS} | {'android-build','android-room-schema','android-tablet-kit'}
    return {'build':metadata,'build_job':builds[0]['html_url'],'android_python_tests':python_tests,
            'jvm':totals,'lint':{'errors':errors,'warnings':warnings},'profiles':reports,
            'device_executions':219,'observed_interruptions':6,
            'skipped_dispatch_only_jobs':sorted(skipped)}, expected_artifacts


def guide(args, run):
    assert run['event'] == 'workflow_dispatch'
    assert len(run['jobs']) == 2 and all(x['conclusion'] == 'success' for x in run['jobs'])
    assert {x['name'] for x in run['jobs']} == {'exercise (26)','exercise (37.0)'}
    results = []
    for api in ('26','37.0'):
        folder = args.artifacts / ('android-recovery-guide-' + api)
        evidence = folder / 'recovery-evidence'
        with patch.object(recovery, 'write_json') as output:
            actual = recovery.exercise(evidence)
        assert output.call_count == 1 and actual == read(evidence / 'independent-verification.json')
        assert (actual['api'],actual['scenarios'],actual['instrumentation_tests'],actual['observed_interruptions']) == (api.split('.')[0],33,30,3)
        assert actual['apk_sha256'] == APK and actual['test_apk_sha256'] == TEST_APK
        assert actual['guide_sha256'] == sha256(GUIDE)
        original = read(folder / 'originals/original-verification.json')
        assert original['passed'] and len(original['checksum_entries']) == 14
        assert original['apk_sha256'] == APK and original['test_apk_sha256'] == TEST_APK
        results.append({'api':actual['api'],'scenarios':33,'instrumentation_tests':30,'observed_interruptions':3,
                        'raw_data_rechecked':True,'guide_sha256':actual['guide_sha256']})
    return {'apis':results,'scenarios':66,'instrumentation_tests':60,'observed_interruptions':6,
            'guide_sha256':sha256(GUIDE)}, {'android-recovery-guide-26','android-recovery-guide-37.0'}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('kind', choices=('regression','guide'))
    parser.add_argument('--artifacts', type=Path, required=True)
    parser.add_argument('--run', type=stable.positive_int, required=True)
    parser.add_argument('--source', required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--expected-python-tests', type=stable.positive_int, default=98)
    args = parser.parse_args()
    if args.output.resolve().is_relative_to(args.artifacts.resolve()):
        parser.error('Write new verification outside the retained artifact directory')
    run = workflow(args.run, args.source)
    verified, names = archives(args.artifacts, args.run, args.source, run['createdAt'])
    result, expected = (regression if args.kind == 'regression' else guide)(args, run)
    assert names == expected, (names, expected)
    result.update(passed=True, recorded_at=datetime.now(timezone.utc).isoformat(), kind=args.kind,
                  source=args.source, workflow=run, artifacts=verified,
                  operation='Independent recheck of retained original bytes; no new device execution')
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2) + '\n', encoding='utf-8')
    print(json.dumps({'passed':True,'kind':args.kind,'artifacts':len(verified),'output':str(args.output)}))


if __name__ == '__main__':
    main()
