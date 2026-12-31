#!/usr/bin/env python3
"""Reject successful Gradle invocations which did not execute the required tests."""
from pathlib import Path
import xml.etree.ElementTree as ET

root = Path(__file__).resolve().parents[3]
reports = root / "apps/android/app/build/test-results/testDebugUnitTest"
suites = [ET.parse(path).getroot() for path in reports.glob("TEST-*.xml")]
assert suites, "No JUnit XML reports: custom Kotlin test source sets may not be configured"
classes = {suite.attrib["name"] for suite in suites}
assert {"org.ielts.evo.android.ReadingScorerTest", "org.ielts.evo.android.PracticeClockTest", "org.ielts.evo.android.AnnotationContentTest", "org.ielts.evo.android.BackupArchiveTest", "org.ielts.evo.android.BackupExporterTest", "org.ielts.evo.android.BackupImporterTest", "org.ielts.evo.android.RestoreCoordinationTest"} <= classes, classes
assert {"org.ielts.evo.android.ReadingSetTest", "org.ielts.evo.android.BackupV2Test"} <= classes, classes
assert "org.ielts.evo.android.MistakeReviewTest" in classes, classes
assert {"org.ielts.evo.android.VocabularyTest", "org.ielts.evo.android.BackupV4Test"} <= classes, classes
assert {"org.ielts.evo.android.DictationTest", "org.ielts.evo.android.DictationViewModelTest", "org.ielts.evo.android.BackupV5Test"} <= classes, classes
assert {"org.ielts.evo.android.LearningStatisticsTest", "org.ielts.evo.android.VocabularyStudyTrackerTest", "org.ielts.evo.android.StatisticsViewModelTest", "org.ielts.evo.android.BackupV6Test"} <= classes, classes
count = sum(int(s.attrib["tests"]) for s in suites)
assert count >= 101, f"Expected at least 101 JVM tests, found {count}"
assert all(int(s.attrib.get("failures", 0)) == 0 and int(s.attrib.get("errors", 0)) == 0 and int(s.attrib.get("skipped", 0)) == 0 for s in suites)
print(f"Verified {count} executed JVM tests with no failures or skips")
