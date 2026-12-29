from contextlib import closing
from pathlib import Path
import sqlite3
import tempfile
import unittest

import convert_dictionary as converter


class DictionaryConversionTests(unittest.TestCase):
    def test_pinned_complete_dictionary_matches_generated_resource(self):
        result = converter.build(check=True)
        self.assertEqual(770611, result["rows"])
        self.assertEqual(770238, result["withChinese"])
        self.assertEqual(160884, result["withEnglish"])

    def test_normalization_preserves_internal_word_boundaries(self):
        self.assertEqual("café", converter.normalize("  CAFE\u0301  "))
        self.assertNotEqual(converter.normalize("re-sign"), converter.normalize("resign"))
        self.assertEqual("can't", converter.normalize("CAN'T"))

    def test_rejects_changed_original_and_missing_fields(self):
        with self.assertRaises(ValueError):
            list(converter.source_rows(b"altered"))
        with self.assertRaises(ValueError):
            list(converter.source_rows(b"word,translation\nbank,bank\n", pinned=False))

    def test_aliases_are_explicit_not_guessed(self):
        self.assertEqual({("studied", "study"), ("studies", "study")},
                         set(converter.aliases("study", "p:studied/d:studied/s:studies/1:p")))
        self.assertEqual([("teeth", "tooth")], list(converter.aliases("teeth", "0:tooth/1:s")))

    def test_indexed_exact_prefix_and_dangling_alias_behavior(self):
        def row(word, exchange=""):
            return dict.fromkeys(converter.COLUMNS, "") | dict(word=word, translation="a, b\\nc", exchange=exchange)
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "dict.db"
            counts = converter.populate(path, [row("study", "p:studied"), row("studied", "0:study"), row("missing", "0:absent")])
            self.assertEqual(1, counts["unavailableAliasTargets"])
            with closing(sqlite3.connect(path)) as db:
                self.assertEqual([("study",)], db.execute("SELECT target FROM aliases WHERE form=?", ("studied",)).fetchall())
                self.assertEqual([("studied",), ("study",)], db.execute("SELECT word FROM entries WHERE key>=? AND key<? ORDER BY key LIMIT 20", ("stud", "stud\U0010ffff")).fetchall())
                self.assertIn("SEARCH", db.execute("EXPLAIN QUERY PLAN SELECT * FROM entries WHERE key=?", ("study",)).fetchone()[3])
                self.assertEqual("a, b\\nc", db.execute("SELECT translation FROM entries WHERE key='study'").fetchone()[0])
        self.assertEqual(converter.compress(b"source"), converter.compress(b"source"))

    def test_duplicate_normalized_words_fail_instead_of_overwriting(self):
        sample = [dict(word=word, phonetic="", definition="meaning", translation="", exchange="") for word in ("Study", "study")]
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaises(sqlite3.IntegrityError):
                converter.populate(Path(directory) / "dict.db", sample)


if __name__ == "__main__":
    unittest.main()
