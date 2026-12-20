package org.ielts.evo.android

import org.ielts.evo.android.domain.*
import org.junit.Assert.*
import org.junit.Test

class AnnotationContentTest {
    private val asset = ReadingAsset(1, "example", "Example", "P1", "high", SourceInfo("commit", "path", "a".repeat(64)),
        listOf(ContentBlock(text = "Same word. Same word. 😀 end")), emptyList())

    @Test fun versionsTrackProvenanceAndRenderedBlocksButNotUnrelatedPackCommits() {
        val key = AnnotationContent.versionId(asset)
        assertEquals(key, AnnotationContent.versionId(asset.copy(source = asset.source.copy(commit = "another-commit"))))
        assertNotEquals(key, AnnotationContent.versionId(asset.copy(id = "other")))
        assertNotEquals(key, AnnotationContent.versionId(asset.copy(schemaVersion = 2)))
        assertNotEquals(key, AnnotationContent.versionId(asset.copy(source = asset.source.copy(sha256 = "b".repeat(64)))))
        assertNotEquals(key, AnnotationContent.versionId(asset.copy(passage = listOf(ContentBlock(text = "Changed by the converter")))))
        assertNotEquals(key, AnnotationContent.versionId(asset.copy(passage = listOf(asset.passage[0].copy(spans = listOf(Emphasis(0, 4, bold = true)))))))
    }

    @Test fun repeatedQuotesAndOverlappingRangesKeepTheirExactPositions() {
        val first = AnnotationContent.anchor(asset, 0, 0, 4)
        val second = AnnotationContent.anchor(asset, 0, 11, 15)
        assertEquals("Same", first.quote)
        assertEquals(first.quote, second.quote)
        assertNotEquals(first, second)
        AnnotationContent.validate(asset, AnnotationContent.anchor(asset, 0, 0, 9))
        AnnotationContent.validate(asset, AnnotationContent.anchor(asset, 0, 5, 15))
    }

    @Test fun utf16RangesCannotSplitSurrogatesOrEscapeTheirBlock() {
        val emoji = asset.passage[0].text.indexOf("😀")
        assertEquals("😀", AnnotationContent.anchor(asset, 0, emoji, emoji + 2).quote)
        for ((block, start, end) in listOf(Triple(0, emoji, emoji + 1), Triple(0, emoji + 1, emoji + 2),
            Triple(-1, 0, 4), Triple(1, 0, 4), Triple(0, -1, 4), Triple(0, 4, 4), Triple(0, 0, 100), Triple(0, 4, 5))) {
            assertThrows(IllegalArgumentException::class.java) { AnnotationContent.anchor(asset, block, start, end) }
        }
        assertThrows(IllegalArgumentException::class.java) {
            AnnotationContent.validate(asset, AnnotationAnchor(0, 0, 4, "different"))
        }
    }
}
