package org.ielts.evo.android

import androidx.test.platform.app.InstrumentationRegistry
import org.ielts.evo.android.domain.*

/** Test-APK-only frozen content; production assets contain only the current pack. */
fun phaseOnePack(): ReadingPack = InstrumentationRegistry.getInstrumentation().context.assets
    .open("phase1-pack.json").bufferedReader(Charsets.UTF_8).use { EvoJson.decodeFromString(it.readText()) }

fun changedRubber(asset: ReadingAsset): ReadingAsset = asset.copy(
    title = "Updated Rubber",
    source = asset.source.copy(sha256 = "0".repeat(64)),
    passage = listOf(ContentBlock(text = "Revised passage content for the compatibility test.")),
    groups = asset.groups.map { group -> group.copy(questions = group.questions.map { question ->
        if (question.id == "q1") question.copy(correctAnswers = listOf("TRUE"), explanation = "Revised explanation.") else question
    }) },
)
