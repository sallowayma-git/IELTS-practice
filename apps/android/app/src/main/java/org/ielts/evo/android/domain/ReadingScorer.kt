package org.ielts.evo.android.domain

import kotlin.math.roundToInt

/** Kotlin adaptation of upstream reading/scoring.rs at ca4f15bd497a (GPL-3.0). */
object ReadingScorer {
    private val punctuation = "\"'`()[]{}<>.,;:!?"
    private fun String.asciiLower() = map { if (it in 'A'..'Z') it + 32 else it }.joinToString("")
    private fun typography(value: String): String = value
        .replace(Regex("[“”]"), "\"").replace(Regex("[‘’]"), "'")
        .replace(Regex("[‐‑‒–—]"), "-")

    fun normalizeToken(value: String): String {
        val cleaned = typography(value).split(Regex("[\\s\\p{Z}\u0085]+"))
            .filter(String::isNotEmpty).joinToString(" ")
            .trim { it.isWhitespace() || it in punctuation }
        val lowered = cleaned.asciiLower()
        return when {
            lowered in listOf("true", "t", "yes", "y") -> "true"
            lowered in listOf("false", "f", "no", "n") -> "false"
            lowered in listOf("ng", "notgiven", "not-given", "not given") -> "not given"
            cleaned.length == 1 && cleaned[0].isAsciiLetter() -> cleaned.uppercase()
            cleaned.length > 2 && cleaned[0].isAsciiLetter() && cleaned[1] in ".)" -> cleaned[0].uppercase()
            else -> cleaned
        }
    }

    private fun Char.isAsciiLetter() = this in 'a'..'z' || this in 'A'..'Z'

    fun splitTokens(raw: String): List<String> {
        val value = typography(raw).trim()
        for (delimiter in listOf(Regex("[,/;，、]"), Regex("[\\s\\p{Z}\u0085]+"))) {
            val parts = value.split(delimiter).map(String::trim).filter(String::isNotEmpty)
            if (parts.size >= 2 && parts.all { it.length == 1 && it[0].isAsciiLetter() }) {
                return parts.map(::normalizeToken).filter(String::isNotEmpty)
            }
        }
        return listOf(normalizeToken(value)).filter(String::isNotEmpty)
    }

    fun equivalent(left: String, right: String): Boolean {
        val a = normalizeToken(left)
        val b = normalizeToken(right)
        if (a.isEmpty() || b.isEmpty()) return false
        if (a == b) return true
        if ((a.length == 1 && a[0] in 'A'..'Z') || (b.length == 1 && b[0] in 'A'..'Z')) return false
        fun loose(s: String) = s.asciiLower().filter { it in 'a'..'z' || it in '0'..'9' }
        return loose(a).isNotEmpty() && loose(a) == loose(b)
    }

    private fun sameSet(left: List<String>, right: List<String>): Boolean {
        val a = left.distinct()
        val b = right.distinct()
        return a.size == b.size && a.all { x -> b.any { y -> equivalent(x, y) } }
    }

    fun compare(user: List<String>, question: Question): Boolean? {
        // Each scalar answer uses upstream's letter-list splitting. Array-valued
        // answers preserve array element semantics instead of splitting twice.
        val actual = if (user.size == 1) splitTokens(user.single()) else user.map(::normalizeToken).filter(String::isNotEmpty)
        val expected = if (question.matchMode == "single") question.correctAnswers.flatMap(::splitTokens)
            else question.correctAnswers.map(::normalizeToken).filter(String::isNotEmpty)
        if (actual.isEmpty() && expected.isEmpty()) return null
        if (actual.isEmpty() || expected.isEmpty()) return false
        return when (question.matchMode) {
            "set" -> sameSet(actual, expected)
            "alternatives" -> if (actual.size == 1) expected.any { equivalent(it, actual.single()) } else sameSet(actual, expected)
            else -> if (actual.size > 1 || expected.size > 1) sameSet(actual, expected) else equivalent(actual.single(), expected.single())
        }
    }

    fun score(asset: ReadingAsset, answers: Map<String, List<String>>): ScoreResult {
        val aligned = answers.toMutableMap()
        for (group in asset.groups.filter { it.sharedSelection }) {
            val selected = group.questions.mapNotNull { aligned.remove(it.id) }.toMutableList()
            val unmatched = mutableListOf<Question>()
            for (question in group.questions) {
                val hit = selected.indexOfFirst { compare(it, question) == true }
                if (hit >= 0) aligned[question.id] = selected.removeAt(hit) else unmatched.add(question)
            }
            unmatched.zip(selected).forEach { (q, answer) -> aligned[q.id] = answer }
        }
        val comparisons = asset.questions.map { question ->
            val answer = aligned[question.id].orEmpty()
            AnswerComparison(question.id, answer, question.correctAnswers, compare(answer, question), question.weight)
        }
        val total = comparisons.sumOf { it.weight }
        val correct = comparisons.filter { it.isCorrect == true }.sumOf { it.weight }
        val accuracy = if (total > 0) correct / total else 0.0
        return ScoreResult(correct, total, accuracy, (accuracy * 100).roundToInt(), comparisons)
    }
}
