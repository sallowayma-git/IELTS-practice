# Preserved failed attempts

Failed, skipped or incomplete required tests are not credited as passes.
These reports retain the original outcomes independently of later runs.

| Run | Source | Failure | Evidence and action |
| --- | --- | --- | --- |
| [50758243174](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50758243174), trusted Beta, attempt 1 | `9bb73a4ff02b43f8b1fe2b4e45b2e69df5b4d3f2` | Both API 26 upgrade jobs failed before collecting the baseline snapshot: `run-as: exec failed for test: Permission denied`. | [P1 report](50758243174-api26-p1.json), [P2-04 report](50758243174-api26-p2-04.json). Fixed in `a72c32589c63c4d1f9b5de53a9b1fc983a9b58c6`: invoke the shell builtin with the remote command quoted, and cover it with a regression test. Both API 37 upgrade jobs passed, but this run did not produce a Beta kit. |
| Same trusted run | Same source | API 37 baseline's wide-layout annotation test lost window focus under a Quickstep ANR dialog. | [Device report](50758243174-api37-tablet.json), [reviewed screenshot](50758243174-api37-quickstep.png). The test remained failed; the complete required matrix is run again on the corrected candidate. |
| [50758210428](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50758210428), PR, attempt 1 | Same source branch commit; PR merge checkout and ephemeral signing | API 37 phone and tablet adaptation checks timed out or lost focus. Screenshots show a Quickstep ANR dialog covering the application. | [Phone report](50758210428-api37-phone.json), [phone screenshot](50758210428-api37-phone-quickstep.png), [tablet report](50758210428-api37-tablet.json), [tablet screenshot](50758210428-api37-tablet-quickstep.png). No tests were waived. The next PR run executes the existing complete device matrix. |
| [50760553647](https://github.com/k-undurkhaan-2/EVO-in-Android/actions/runs/50760553647), PR, attempt 1 | `a72c32589c63c4d1f9b5de53a9b1fc983a9b58c6`; PR merge checkout and ephemeral signing | API 37 tablet-large-font adaptation was interrupted by another Quickstep ANR dialog. | [Report](50760553647-api37-tablet-large-font.json), [reviewed screenshot](50760553647-api37-tablet-large-font-quickstep.png). The failed checks are retained and require a complete successful execution on the review candidate. |

The reviewed screenshots support a launcher/system interruption for those API 37
failures. They do not establish a general absence of application defects. Each
new run must independently pass its required checks; a previous partial pass is
not substituted for missing evidence.

The local test of the Android 8 correction also checked ADB shell quoting against
the connected device: an existing fixed database path returned success and a
nonexistent fixed path returned status 1. The Python regression suite passed all
52 tests after the correction, including the original-archive expiry case.

Full CI logs and artifacts remain linked from the runs. Downloaded copies are
retained in the ignored local `artifacts/p2-05/` directory. Physical evidence uses
the successful build output of the first trusted run and is reported separately;
it does not turn that CI run into a passing run.
