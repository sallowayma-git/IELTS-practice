package org.ielts.evo.android

import kotlinx.serialization.json.*
import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

class ReadingScorerTest {
    private fun resource(path: String) = javaClass.classLoader!!.getResourceAsStream(path)!!.bufferedReader().use { it.readText() }
    private val pack by lazy { EvoJson.decodeFromString<ReadingPack>(resource("reading/pack.json")) }
    private fun question(correct: List<String>, mode: String = "single", weight: Double = 1.0) = Question("q1", "1", "Test", "text", correctAnswers = correct, matchMode = mode, weight = weight)

    @Test fun pinnedNormalizationExamples() {
        val cases = EvoJson.parseToJsonElement(resource("scoring-cases.json")).jsonObject
        for (case in cases.getValue("normalization").jsonArray) {
            val c = case.jsonArray
            assertEquals(c[0].jsonPrimitive.content, c[1].jsonPrimitive.content, ReadingScorer.normalizeToken(c[0].jsonPrimitive.content))
        }
        for (case in cases.getValue("equivalence").jsonArray) {
            val c = case.jsonArray
            assertEquals(c.toString(), c[2].jsonPrimitive.boolean, ReadingScorer.equivalent(c[0].jsonPrimitive.content, c[1].jsonPrimitive.content))
        }
    }
    @Test fun allApprovedQuestionsScoreAndBlankAnswersDoNot() {
        assertEquals(12, pack.assets.size)
        assertEquals(160, pack.assets.sumOf { it.questions.size })
        for (asset in pack.assets) {
            val full = ReadingScorer.score(asset, asset.questions.associate { it.id to it.correctAnswers })
            assertEquals(asset.id, asset.questions.size.toDouble(), full.correct, 0.0)
            assertEquals(100, full.percentage)
            assertEquals(asset.questions.size.toDouble(), full.total, 0.0)
            val blank = ReadingScorer.score(asset, emptyMap())
            assertEquals(0.0, blank.correct, 0.0)
            assertTrue(blank.comparisons.all { it.isCorrect == false })
        }
    }
    @Test fun additionsMatchIndependentScoringFixtures() {
        val fixture = EvoJson.parseToJsonElement(resource("p2-scoring-cases.json")).jsonObject
        assertEquals(pack.sourceCommit, fixture.getValue("sourceCommit").jsonPrimitive.content)
        val assets = fixture.getValue("assets").jsonArray
        assertEquals(pack.assets.drop(6).map { it.id }, assets.map { it.jsonObject.getValue("id").jsonPrimitive.content })
        for (entry in assets) {
            val item = entry.jsonObject
            val asset = pack.assets.single { it.id == item.getValue("id").jsonPrimitive.content }
            for (example in item.getValue("cases").jsonArray) {
                val case = example.jsonObject
                val label = "${asset.id}: ${case.getValue("name").jsonPrimitive.content}"
                val answers = case.getValue("answers").jsonObject.mapValues { (_, value) -> value.jsonArray.map { it.jsonPrimitive.content } }
                val expectedIds = case.getValue("correctIds").jsonArray.map { it.jsonPrimitive.content }
                val score = ReadingScorer.score(asset, answers)
                assertEquals(label, item.getValue("total").jsonPrimitive.double, score.total, 0.0)
                assertEquals(label, expectedIds.size.toDouble(), score.correct, 0.0)
                assertEquals(label, expectedIds, score.comparisons.filter { it.isCorrect == true }.map { it.questionId })
            }
        }
    }
    @Test fun phaseOneSnapshotsStillDecodeExactly() {
        val original = EvoJson.decodeFromString<ReadingPack>(resource("phase1-pack.json"))
        assertEquals(original.assets, pack.assets.take(6))
        assertEquals(original, EvoJson.decodeFromString<ReadingPack>(EvoJson.encodeToString(ReadingPack.serializer(), original)))
    }
    @Test fun sharedChoicesAreOrderIndependentAndRetainPartialCredit() {
        val asset = pack.assets.single { it.id == "p2-high-09" }
        val answers = asset.questions.associate { it.id to it.correctAnswers }.toMutableMap()
        for (group in asset.groups.filter { it.sharedSelection }) {
            val reversed = group.questions.map { answers.getValue(it.id) }.reversed()
            group.questions.zip(reversed).forEach { (q, a) -> answers[q.id] = a }
        }
        assertEquals(13.0, ReadingScorer.score(asset, answers).correct, 0.0)
        answers["q1"] = listOf("A"); answers["q2"] = listOf("A")
        assertEquals(12.0, ReadingScorer.score(asset, answers).correct, 0.0)
        answers["q1"] = emptyList(); answers["q2"] = listOf("D")
        val partial = ReadingScorer.score(asset, answers)
        assertEquals(12.0, partial.correct, 0.0)
        assertEquals(listOf("D"), partial.comparisons.single { it.questionId == "q2" }.userAnswer)
    }
    @Test fun alternativesAndSetAnswersKeepDifferentSemantics() {
        val alternatives = question(listOf("color", "colour"), "alternatives")
        assertEquals(true, ReadingScorer.compare(listOf("colour"), alternatives))
        assertEquals(false, ReadingScorer.compare(listOf("colors"), alternatives))
        val set = question(listOf("A", "C"), "set", 2.0)
        assertEquals(true, ReadingScorer.compare(listOf("C", "A"), set))
        assertEquals(true, ReadingScorer.compare(listOf("A", "A", "C"), set))
        assertEquals(false, ReadingScorer.compare(listOf("A"), set))
        assertEquals(true, ReadingScorer.compare(listOf("C, A"), set))
        assertNull(ReadingScorer.compare(emptyList(), question(emptyList())))
    }
    @Test fun arrayCheckboxWeightContributesToEarnedAndPossibleTotals() {
        val asset = pack.assets.first().copy(groups = listOf(pack.assets.first().groups.first().copy(
            sharedSelection = false,
            questions = listOf(question(listOf("A")), question(listOf("A", "B"), "set", 2.0).copy(id = "q2")),
        )))
        val result = ReadingScorer.score(asset, mapOf("q1" to listOf("A"), "q2" to listOf("A")))
        assertEquals(1.0, result.correct, 0.0)
        assertEquals(3.0, result.total, 0.0)
        assertEquals(33, result.percentage)
    }
    @Test fun sourceIdentifiersAndExplanationMappingsAreComplete() {
        for (asset in pack.assets) {
            assertEquals(pack.sourceCommit, asset.source.commit)
            assertEquals(64, asset.source.sha256.length)
            assertEquals(asset.questions.size, asset.questions.map { it.id }.distinct().size)
            assertTrue(asset.questions.all { it.explanation.isNotBlank() })
            assertTrue(asset.passage.isNotEmpty())
        }
        val p2 = pack.assets.single { it.id == "p2-high-235" }
        assertEquals("q1", p2.questions.first().id)
        assertEquals("14", p2.questions.first().displayNumber)
    }
    @Test fun snapshotsRoundTripWithoutChangingAnswersOrVersions() {
        val asset = pack.assets.first()
        val draft = Draft("test-session", asset.id, "2026-12-18T00:00:00Z", mapOf("q1" to listOf("viii")), setOf("q1"), durationMs = 1234)
        val attempt = Attempt(draft.id, draft, "2026-12-18T00:01:00Z", asset, ReadingScorer.score(asset, draft.answers))
        assertEquals(attempt, EvoJson.decodeFromString<Attempt>(EvoJson.encodeToString(Attempt.serializer(), attempt)))
    }
}
