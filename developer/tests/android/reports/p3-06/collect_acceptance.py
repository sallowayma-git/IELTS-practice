#!/usr/bin/env python3
"""Read-only P3 acceptance, native relationship and original-commit publication snapshot."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[5]
sys.path.insert(0, str(ROOT / 'developer/project'))
from projectctl import Project, has_acceptance

SOURCE = 'k-undurkhaan-2/EVO-in-Android'
BASE = 'sallowayma-git/IELTS-practice'
P2 = 'c0fcf7b45cb95a2ad00b48671ef9b3ba08274c8a'
ACCEPTED = {
    'P3-01': (32, [38], 'a92578db8b0e08837a47dfac03530e51031d6139', 51350284600),
    'P3-02': (33, [39,40], '1a73ea4e3dcfa30a7e9ecee82c191f644eb5a01b', 51561434956),
    'P3-03': (34, [41], 'e0ee89f414da7f997df31be815f1035c7d4277ea', 51591224040),
    'P3-04': (35, [42], '98b4527526d850d61867a22e5509ae286bc94513', 51619978853),
    'P3-05': (36, [43], 'ff72667e47714411bc21d10ffdabafc40c093025', 51739231717),
}


def git(*args):
    return subprocess.check_output(['git',*args], cwd=ROOT, encoding='utf-8').strip()


def api(path):
    return json.loads(subprocess.check_output(['gh','api',path], encoding='utf-8'))


def write(root, name, data):
    (root / name).write_text(json.dumps(data, indent=2) + '\n', encoding='utf-8')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source', required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--report-pr', type=int)
    args = parser.parse_args()
    assert re.fullmatch('[0-9a-f]{40}', args.source)
    args.output.mkdir(parents=True, exist_ok=True)
    config = json.loads((ROOT / 'developer/project/roadmap.json').read_text(encoding='utf-8'))
    project = Project(config)
    phase = project.phases['P3']
    deliveries = project.deliveries(phase)
    assert {issue['number'] for issue in deliveries} == {32,33,34,35,36,37}, 'Review additional phase scope before acceptance'
    assert project.values(project.issue('P3'))['Status'] == 'In Progress'
    assert project.milestone(phase)['state'] == 'open'
    project.check_predecessors(phase)
    project.check_dispatch(project.issue('P3-06'), phase)
    registry, native = [], []
    for task in phase['tasks']:
        issue = project.issue(task['key'])
        assert issue['milestone']['number'] == 3
        assert project.gh.rest(project.base + f"/issues/{issue['number']}/parent")['number'] == 12
        deps = project.gh.pages(project.base + f"/issues/{issue['number']}/dependencies/blocked_by")
        assert {x['number'] for x in deps} == {project.issue(key)['number'] for key in task['depends_on']}
        row = {'key':task['key'],'number':issue['number'],'url':issue['html_url'],
               'criteria':task['acceptance'],'dependencies':task['depends_on'],
               'state':issue['state'],'state_reason':issue['state_reason'],
               'project':project.values(issue),'assignees':[x['login'] for x in issue['assignees']],
               'milestone':3}
        if task['key'] in ACCEPTED:
            number, prs, source, run_id = ACCEPTED[task['key']]
            assert number == issue['number'] and has_acceptance(issue)
            assert issue['state'] == 'closed' and issue['state_reason'] == 'completed'
            assert project.values(issue)['Status'] == 'Done' and project.values(issue)['Health'] != 'Blocked'
            acceptance = issue['body'].split('<!-- evo-acceptance -->',1)[1]
            assert source in acceptance and str(run_id) in acceptance
            subprocess.run(['git','merge-base','--is-ancestor',source,args.source], cwd=ROOT, check=True)
            run = api(f'repos/{SOURCE}/actions/runs/{run_id}')
            assert (run['head_sha'],run['status'],run['conclusion']) == (source,'completed','success')
            row.update(accepted_source=source, primary_run=run['html_url'], pull_requests=prs,
                       acceptance_text_sha256=hashlib.sha256(acceptance.encode()).hexdigest(),
                       evidence_urls=sorted(set(re.findall(r'https://[^\s<>`)\]]+',acceptance))))
        else:
            assert issue['state'] == 'open' and project.values(issue)['Status'] in ('In Progress','In Review')
            prs = [args.report_pr] if args.report_pr else []
            row['acceptance'] = 'Pending separately authorized report merge and exact-main verification'
        for number in prs:
            links = project.gh.gql('''query($pr:Int!,$issue:Int!){repository(owner:"k-undurkhaan-2",name:"EVO-in-Android") {
                pullRequest(number:$pr){number state merged mergeCommit{oid} closingIssuesReferences(first:30){nodes{number}}}
                issue(number:$issue){number closedByPullRequestsReferences(first:30){nodes{number}}}
            }}''', pr=number, issue=issue['number'])['repository']
            assert issue['number'] in [x['number'] for x in links['pullRequest']['closingIssuesReferences']['nodes']]
            assert number in [x['number'] for x in links['issue']['closedByPullRequestsReferences']['nodes']]
            if task['key'] in ACCEPTED:
                assert links['pullRequest']['merged']
                subprocess.run(['git','merge-base','--is-ancestor',links['pullRequest']['mergeCommit']['oid'],args.source],cwd=ROOT,check=True)
            native.append(links)
        registry.append(row)
    open_prs = [x['number'] for x in project.all_issues if 'pull_request' in x and x['state']=='open'
                and ((x.get('milestone') or {}).get('number')==3 or project.values(x).get('Phase')=='P3')]
    assert set(open_prs) == ({args.report_pr} if args.report_pr else set())
    stamp = datetime.now(timezone.utc).isoformat()
    write(args.output,'deliveries.json',{'recorded_at':stamp,'tested_source':args.source,'accepted':5,'required':6,
                                        'additional_deliveries':[],'open_phase_prs':open_prs,'deliveries':registry})
    write(args.output,'native-links.json',{'recorded_at':stamp,'bidirectional_links':native})
    assert api(f'repos/{SOURCE}/branches/main')['commit']['sha'] == args.source
    assert api(f'repos/{BASE}/branches/EVO-in-Android')['commit']['sha'] == args.source
    commits = git('rev-list','--reverse',P2+'..'+args.source).splitlines()
    def verify_commit(sha):
        original, published = (api(f'repos/{repo}/commits/{sha}') for repo in (SOURCE,BASE))
        for entry in (original,published):
            assert entry['sha']==sha and entry['commit']['verification']['verified']
            assert entry['commit']['verification']['reason']=='valid'
        for key in ('author','committer','message'):
            assert original['commit'][key]==published['commit'][key]
        assert original['commit']['tree']['sha']==published['commit']['tree']['sha']
        assert [x['sha'] for x in original['parents']]==[x['sha'] for x in published['parents']]
        for key in ('signature','payload'):
            assert original['commit']['verification'][key]==published['commit']['verification'][key]
        return {'sha':sha,'tree':original['commit']['tree']['sha'],'parents':[x['sha'] for x in original['parents']],
                'metadata_and_signature_identical':True,'both_signatures_verified':True}
    with ThreadPoolExecutor(max_workers=3) as pool:
        verified = list(pool.map(verify_commit,commits))
    publication = api(f'repos/{SOURCE}/actions/runs/51739121327')
    assert publication['head_sha']==args.source and publication['conclusion']=='success'
    write(args.output,'publication.json',{'recorded_at':stamp,'source_main':args.source,'base_branch':args.source,
                                         'previous_accepted_phase':P2,'publication_run':publication['html_url'],
                                         'verified_commits':verified})
    audit = project.audit()
    assert not audit['findings'] and audit['progress']['P3']['accepted_deliveries']==5
    write(args.output,'project-audit.json',audit)
    print(json.dumps({'passed':True,'accepted':5,'required':6,'native_pr_links':len(native),
                      'original_commits_verified':len(verified),'open_phase_prs':open_prs}))


if __name__ == '__main__':
    main()
