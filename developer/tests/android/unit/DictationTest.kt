package org.ielts.evo.android

import java.util.UUID
import kotlin.random.Random
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

class DictationTest {
    private val at = "2026-12-30T00:00:00Z"
    private val voice = DictationVoice("test.engine", "Offline English", "1", "en-GB", "en-GB")
    private fun entry(word: String, meaning: String = "meaning") = VocabularyEntry(UUID.randomUUID().toString(), word,
        meaning, "note", createdAt = at, updatedAt = at)
    private fun draft(vararg words: String): DictationDraft {
        val items = DictationSelection.items(words.map { entry(it) }, random = Random(3))
        return DictationDraft(UUID.randomUUID().toString(), items, items.map { DictationProgress() }, voice, at, at)
    }
    private fun rejects(block: () -> Unit) { assertTrue(runCatching(block).isFailure) }

    @Test fun comparisonPreservesSpellingAndNormalizesEverySupportedWhitespace() {
        assertTrue(DictationComparison.correct("café", " CAFE\u0301 "))
        for (space in "\t\n\u000b\u000c\r \u0085\u00a0\u1680\u2000\u2001\u2002\u2003\u2004\u2005\u2006\u2007\u2008\u2009\u200a\u2028\u2029\u202f\u205f\u3000")
            assertTrue(DictationComparison.correct("ice cream", "${space}ICE${space}${space}CREAM${space}"))
        for ((word, answer) in listOf("re-sign" to "resign", "can't" to "cant", "study" to "studies", "cat" to "cats", "don't" to "don’t"))
            assertFalse(DictationComparison.correct(word, answer))
        assertFalse(DictationComparison.correct("word", "\u00a0"))
        assertFalse(DictationComparison.correct("word", "\u001cword"))
        assertFalse(DictationComparison.correct("word", "\u200bword"))
    }
    @Test fun selectionGroupsMeaningsAndFreezesOneSeededOrder() {
        val bank = entry("bank", "finance")
        val shore = entry(" BANK ", "shore")
        val values = listOf(bank, shore, entry("ice cream"), entry("ice  cream", "dessert"))
        val first = DictationSelection.items(values, random = Random(8))
        assertEquals(first, DictationSelection.items(values, random = Random(8)))
        assertEquals(2, first.size)
        assertEquals(2, first.single { it.key == "bank" }.entries.size)
        assertEquals(setOf(bank, shore), first.single { it.key == "bank" }.entries.toSet())
        assertEquals(2, DictationSelection.items(values, 10).size)
        assertEquals(10, DictationSelection.items((1..25).map { entry("word$it") }, 10).size)
        assertEquals(20, DictationSelection.items((1..25).map { entry("word$it") }, 20).size)
        rejects { DictationSelection.items(emptyList()) }
        rejects { DictationSelection.items(listOf(bank, bank)) }
        rejects { DictationSelection.items(listOf(entry("x".repeat(4001)))) }
    }
    @Test fun cannotSubmitBeforeListeningOrRewriteFeedback() {
        val original = draft("one", "two")
        original.validate()
        rejects { original.answered(false) }
        val heard = original.heard(voice).input(original.items[0].word.uppercase())
        heard.validate()
        val feedback = heard.answered(false)
        feedback.validate()
        assertTrue(feedback.current.answer!!.correct)
        rejects { feedback.input("changed") }
        rejects { feedback.answered(false) }
        val next = feedback.next()
        next.validate()
        assertEquals(1, next.index)
        assertEquals(feedback.progress[0], next.progress[0])
        assertEquals(DictationProgress(), next.current)
    }
    @Test fun completedRoundRetainsUnknownInputAndExactVoice() {
        val original = draft("word").heard(voice).input("word")
        val completed = original.answered(true)
        val result = DictationAttempt(completed.id, completed.updatedAt, completed)
        result.validate()
        assertEquals(0, result.correct)
        assertEquals(1, result.total)
        assertEquals("word", result.draft.current.answer!!.input)
        assertEquals(voice, result.draft.current.voice)
        rejects { completed.validate() }
        rejects { completed.next() }
        rejects { result.copy(submittedAt = at).validate() }
    }
    @Test fun invalidSnapshotsCannotRestoreUnheardScoresOrFutureProgress() {
        val original = draft("one", "two")
        rejects { original.copy(index = 1).validate() }
        rejects { original.copy(policyVersion = 2).validate() }
        rejects { original.copy(progress = listOf(DictationProgress(), DictationProgress(input = "future"))).validate() }
        rejects { original.copy(progress = listOf(DictationProgress(plays = 1), DictationProgress())).validate() }
        rejects { voice.copy(locale = "fr-FR").validate() }
        val feedback = original.heard(voice).answered(false)
        rejects { feedback.copy(progress = feedback.progress.toMutableList().also {
            it[0] = it[0].copy(answer = it[0].answer!!.copy(correct = true))
        }).validate() }
    }
    @Test fun frozenRoundDoesNotRequireLiveVocabularyAndRoundIdsStayIndependent() {
        val original = draft("saved")
        val stored = EvoJson.encodeToString(DictationDraft.serializer(), original)
        val recreated = EvoJson.decodeFromString<DictationDraft>(stored)
        recreated.validate()
        assertEquals(original, recreated)
        assertNotEquals(original.id, draft("saved").id)
    }
}
