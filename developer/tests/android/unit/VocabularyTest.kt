package org.ielts.evo.android

import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

class VocabularyTest {
    private fun entry() = VocabularyEntry("84ea0ccd-fbd0-4113-a69f-7a7ce0b2123c", " Study ", "n. 学习", "note", null,
        emptyList(), "2026-12-29T00:00:00Z", "2026-12-29T00:00:00Z")
    private fun rejects(block: () -> Unit) { assertTrue(runCatching(block).isFailure) }

    @Test fun identityNormalizesWordsAndDefinitionWhitespaceWithoutSemanticMerging() {
        assertEquals(entry().identity, entry().copy(word = "STUDY", meaning = "n.\u00a0学习").identity)
        for (space in "\t\n\u000b\u000c\r \u0085\u00a0\u1680\u2000\u2001\u2002\u2003\u2004\u2005\u2006\u2007\u2008\u2009\u200a\u2028\u2029\u202f\u205f\u3000") {
            assertEquals("a b", VocabularyText.meaning("${space}a${space}${space}b${space}"))
        }
        assertNotEquals(entry().identity, entry().copy(meaning = "n. 研究").identity)
        assertNotEquals(VocabularyText.word("re-sign"), VocabularyText.word("resign"))
        assertEquals("café", VocabularyText.word(" CAFE\u0301 "))
        assertEquals("café", VocabularyText.word("\u0085CAFE\u0301\u3000"))
        assertNotEquals(VocabularyText.identity("a:b", "c"), VocabularyText.identity("a", "b:c"))
    }
    @Test fun dictionaryLinesRetainCommasAndIndependentLanguages() {
        val value = DictionaryEntry("bank", "bank", "", "n. a financial institution\\nn. a slope", "n. 银行, 岸\\nv. 存款", "")
        value.validate()
        assertEquals(listOf("zh", "zh", "en", "en"), value.senses().map { it.language })
        assertEquals("n. 银行, 岸", value.senses().first().text)
        rejects { value.copy(key = "wrong").validate() }
    }
    @Test fun invalidVocabularyIsRejectedBeforePersistenceOrRestore() {
        entry().validate()
        rejects { entry().copy(id = "bad").validate() }
        rejects { entry().copy(meaning = "\u00a0").validate() }
        rejects { entry().copy(revision = -1).validate() }
        rejects { entry().copy(updatedAt = "2026-12-28T00:00:00Z").validate() }
    }
    @Test fun paragraphSnapshotsValidateUtf16AndRetainOriginalContext() {
        val context = VocabularyContextSnapshot("asset", "Original", "a".repeat(64), 1,
            SourceInfo("commit", "original.json", "b".repeat(64)), 2, "A 😀 word.", 5, 9, "word")
        context.validate()
        entry().copy(contexts = listOf(context)).validate()
        rejects { context.copy(start = 3, end = 4, quote = "\uDE00").validate() }
        rejects { context.copy(quote = "changed").validate() }
        rejects { entry().copy(contexts = listOf(context, context)).validate() }
        rejects { entry().copy(contexts = listOf(context, context.copy(start = 0, end = 1, quote = "A", text = "A 😀 other."))).validate() }
    }
}
