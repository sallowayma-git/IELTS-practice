package org.ielts.evo.android.domain

import java.security.MessageDigest
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString

/** Offsets use Android/Kotlin UTF-16 indices, within one frozen content block. */
@Serializable
data class AnnotationAnchor(val blockIndex: Int, val start: Int, val end: Int, val quote: String)

@Serializable
data class PassageAnnotation(
    val id: String,
    val versionId: String,
    val anchor: AnnotationAnchor,
    val note: String,
    val createdAt: String,
    val updatedAt: String,
    val revision: Long = 0,
)

data class AnnotationVersion(val id: String, val assetId: String, val title: String, val createdAt: String, val count: Int)

object AnnotationContent {
    @Serializable
    private data class Identity(val assetId: String, val schemaVersion: Int, val sourceHash: String, val passage: List<ContentBlock>)

    fun versionId(asset: ReadingAsset): String {
        val bytes = EvoJson.encodeToString(Identity(asset.id, asset.schemaVersion, asset.source.sha256, asset.passage)).toByteArray(Charsets.UTF_8)
        return MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it.toInt() and 255) }
    }

    fun anchor(asset: ReadingAsset, blockIndex: Int, start: Int, end: Int): AnnotationAnchor {
        val text = asset.passage.getOrNull(blockIndex)?.text ?: throw IllegalArgumentException("Unknown passage block")
        require(start >= 0 && start < end && end <= text.length) { "Invalid selection" }
        fun boundary(index: Int) = index == 0 || index == text.length ||
            !(text[index - 1].isHighSurrogate() && text[index].isLowSurrogate())
        require(boundary(start) && boundary(end)) { "Selection splits a Unicode character" }
        val quote = text.substring(start, end)
        require(quote.isNotBlank()) { "Empty selection" }
        return AnnotationAnchor(blockIndex, start, end, quote)
    }

    fun validate(asset: ReadingAsset, selection: AnnotationAnchor) {
        require(anchor(asset, selection.blockIndex, selection.start, selection.end) == selection) { "Selection does not match its content snapshot" }
    }
}
