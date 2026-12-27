package org.ielts.evo.android

import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

class ReadingSetTest {
    private fun resource(name: String) = javaClass.classLoader!!.getResourceAsStream(name)!!.bufferedReader().use { it.readText() }
    private val pack = EvoJson.decodeFromString<ReadingPack>(resource("reading/pack.json"))
    private val catalog = EvoJson.decodeFromString<ReadingSetCatalog>(resource("reading/sets.json"))
    private val sets = catalog.sets.map { d -> ReadingSetSnapshot(d, d.assetIds.map { id -> pack.assets.single { it.id == id } }) }
    private fun draft(set: ReadingSetSnapshot) = SetDraft("draft", set.definition.id, "2026-12-27T00:00:00Z",
        set.assets.associate { it.id to SetPassageState(currentQuestionId = "q1") }, set.assets.first().id)

    @Test fun all160PositionsMatchIndependentPinnedSourceAnswersIncludingEmptyWrongAndPartial() {
        val fixture = EvoJson.parseToJsonElement(resource("set-scoring-cases.json")).jsonObject
        assertEquals(pack.sourceCommit, fixture.getValue("sourceCommit").jsonPrimitive.content)
        assertEquals(4, sets.size)
        for (entry in fixture.getValue("sets").jsonArray) {
            val row = entry.jsonObject
            val set = sets.single { it.definition.id == row.getValue("id").jsonPrimitive.content }
            set.validate()
            val answers = row.getValue("answers").jsonObject.mapValues { (_, a) -> a.jsonObject.mapValues { (_, q) -> q.jsonArray.map { it.jsonPrimitive.content } } }
            val full = draft(set).copy(passages = draft(set).passages.mapValues { (id, p) -> p.copy(answers = answers.getValue(id)) })
            assertEquals(row.getValue("correct").jsonPrimitive.double, ReadingSetScorer.score(set, full, full.startedAt).correct, 0.0)
            val blank = draft(set)
            assertEquals(0.0, ReadingSetScorer.score(set, blank, blank.startedAt).correct, 0.0)
            val wrong = full.copy(passages = full.passages.mapValues { (_, p) -> p.copy(answers = p.answers.mapValues { listOf("__incorrect__") }) })
            assertEquals(0.0, ReadingSetScorer.score(set, wrong, wrong.startedAt).correct, 0.0)
            val partial = full.copy(passages = full.passages.mapValues { (_, p) -> p.copy(answers = p.answers.filterKeys { it == "q1" }) })
            assertEquals(row.getValue("firstQuestionPerPassageCorrect").jsonPrimitive.double, ReadingSetScorer.score(set, partial, partial.startedAt).correct, 0.0)
            val reversed = full.copy(passages = full.passages.mapValues { (id, p) ->
                val changed = p.answers.toMutableMap()
                set.assets.single { it.id == id }.groups.filter { it.sharedSelection }.forEach { g ->
                    g.questions.zip(g.questions.map { p.answers.getValue(it.id) }.reversed()).forEach { (q, a) -> changed[q.id] = a }
                }
                p.copy(answers = changed)
            })
            val result = ReadingSetScorer.score(set, reversed, reversed.startedAt)
            assertEquals(40.0, result.correct, 0.0)
            assertEquals(listOf(13.0, 13.0, 14.0), set.assets.map { result.scores.getValue(it.id).total })
            assertEquals(result, EvoJson.decodeFromString<SetAttempt>(EvoJson.encodeToString(result)))
        }
    }

    @Test fun repeatedQuestionIdsAreScopedAndSharedChoiceDuplicatesDoNotEarnExtraCredit() {
        val set = sets.first()
        var value = draft(set)
        value = value.updated(value.passageDraft().copy(answers = mapOf("q1" to listOf("viii")), passageOffset = 53))
        value = value.copy(activeAssetId = set.assets[1].id)
        value = value.updated(value.passageDraft().copy(answers = mapOf("q1" to listOf("A"), "q2" to listOf("A")), marked = setOf("q1"), questionIndex = 3))
        assertEquals(listOf("viii"), value.passageDraft(set.assets[0].id).answers["q1"])
        assertEquals(53, value.passageDraft(set.assets[0].id).passageOffset)
        val result = ReadingSetScorer.score(set, value, value.startedAt)
        assertEquals(1.0, result.scores.getValue(set.assets[1].id).correct, 0.0)
        assertEquals(value, EvoJson.decodeFromString<SetDraft>(EvoJson.encodeToString(value)))
    }

    @Test fun inventoryAndSnapshotValidationRejectIncompleteOrMisnumberedContent() {
        val set = sets.first()
        fun rejects(block: () -> Unit) { try { block(); fail("Expected invalid set") } catch (_: IllegalArgumentException) {} }
        rejects { set.copy(assets = set.assets.take(2)).validate() }
        rejects { set.copy(assets = set.assets.reversed()).validate() }
        rejects { set.copy(definition = set.definition.copy(assetSha256 = emptyMap())).validate() }
        val asset = set.assets.first()
        val group = asset.groups.first()
        val invalid = asset.copy(groups = listOf(group.copy(questions = group.questions.map { it.copy(displayNumber = "1") })) + asset.groups.drop(1))
        rejects { set.copy(assets = listOf(invalid) + set.assets.drop(1)).validate() }
        rejects { draft(set).copy(passages = emptyMap()).validate(set) }
    }
}
