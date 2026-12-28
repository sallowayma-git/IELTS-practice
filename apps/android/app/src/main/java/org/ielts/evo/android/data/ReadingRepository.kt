package org.ielts.evo.android.data

import android.content.Context
import androidx.room.withTransaction
import java.time.Instant
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.domain.*

data class PracticeSession(val asset: ReadingAsset, val draft: Draft)

interface ReadingRepository {
    val drafts: Flow<List<DraftSummary>>
    val history: Flow<List<AttemptSummary>>
    suspend fun assets(): List<ReadingAsset>
    suspend fun openDraft(assetId: String): PracticeSession
    suspend fun saveDraft(draft: Draft)
    suspend fun submit(draft: Draft): Attempt
    suspend fun attempt(id: String): Attempt
    suspend fun deleteAttempts(ids: Set<String>): Int
    suspend fun deleteHistory(entries: List<AttemptSummary>): Int {
        require(entries.all { it.kind == "passage" })
        return deleteAttempts(entries.map { it.id }.toSet())
    }
}

class RoomReadingRepository(
    private val database: EvoDatabase,
    private val loadPack: suspend () -> ReadingPack,
) : ReadingRepository {
    private val dao = database.readingDao()
    private val catalogMutex = Mutex()
    private var cachedAssets: List<ReadingAsset>? = null
    override val drafts = dao.drafts()
    override val history = dao.history()

    override suspend fun assets(): List<ReadingAsset> = catalogMutex.withLock {
        cachedAssets ?: loadPack().also { pack ->
            require(pack.schemaVersion == 1) { "Unsupported reading pack version" }
            require(pack.assets.map { it.id }.distinct().size == pack.assets.size)
            require(pack.assets.all { it.schemaVersion == 1 && it.questions.isNotEmpty() })
        }.assets.also { cachedAssets = it }
    }

    override suspend fun openDraft(assetId: String): PracticeSession = database.operations.write {
        val asset = assets().single { it.id == assetId }
        database.withTransaction {
            dao.draft(assetId)?.let { row ->
                return@withTransaction PracticeSession(EvoJson.decodeFromString(row.assetJson), EvoJson.decodeFromString(row.draftJson))
            }
            val now = Instant.now().toString()
            val draft = Draft(UUID.randomUUID().toString(), assetId, now, currentQuestionId = asset.questions.first().id)
            dao.insertDraft(DraftEntity(assetId, draft.id, 0, now, EvoJson.encodeToString(draft), EvoJson.encodeToString(asset)))
            PracticeSession(asset, draft)
        }
    }

    override suspend fun saveDraft(draft: Draft) {
        database.operations.write { database.withTransaction {
            // A delayed autosave from a completed session must never recreate it.
            if (dao.attempt(draft.id) != null) return@withTransaction
            val current = requireNotNull(dao.draft(draft.assetId)) { "Draft is unavailable" }
            require(current.draftId == draft.id) { "Draft was replaced" }
            if (current.revision > draft.revision) return@withTransaction
            check(dao.updateDraft(draft.assetId, draft.id, EvoJson.encodeToString(draft), draft.revision, Instant.now().toString()) == 1)
        } }
    }

    override suspend fun submit(draft: Draft): Attempt = database.operations.write { database.withTransaction {
        dao.attempt(draft.id)?.let { return@withTransaction EvoJson.decodeFromString(it.attemptJson) }
        val row = requireNotNull(dao.draft(draft.assetId)) { "Draft is unavailable" }
        require(row.draftId == draft.id && row.revision <= draft.revision) { "A newer draft exists" }
        val asset: ReadingAsset = EvoJson.decodeFromString(row.assetJson)
        val ids = asset.questions.map { it.id }.toSet()
        require(draft.answers.keys.all { it in ids } && draft.marked.all { it in ids })
        val result = ReadingScorer.score(asset, draft.answers)
        val attempt = Attempt(draft.id, draft, Instant.now().toString(), asset, result)
        dao.insertAttempt(AttemptEntity(attempt.id, asset.id, asset.title, attempt.submittedAt,
            result.correct, result.total, draft.durationMs, EvoJson.encodeToString(attempt)))
        collectSubmittedMistakes(database, "passage", EvoJson.encodeToString(attempt))
        dao.removeDraft(draft.id)
        attempt
    } }

    override suspend fun attempt(id: String): Attempt = EvoJson.decodeFromString(
        requireNotNull(dao.attempt(id)) { "Attempt is unavailable" }.attemptJson,
    )

    override suspend fun deleteAttempts(ids: Set<String>): Int {
        if (ids.isEmpty()) return 0
        // Stay below older SQLite bind limits, with one commit for every batch.
        return database.operations.write { database.withTransaction {
            ids.chunked(900).sumOf { dao.deleteAttempts(it) }
        } }
    }

    override suspend fun deleteHistory(entries: List<AttemptSummary>): Int {
        require(entries.all { it.kind in setOf("passage", "set") })
        return database.operations.write { database.withTransaction {
            entries.filter { it.kind == "passage" }.map { it.id }.distinct().chunked(900).sumOf { dao.deleteAttempts(it) } +
                entries.filter { it.kind == "set" }.map { it.id }.distinct().chunked(900).sumOf { database.readingSetDao().deleteAttempts(it) }
        } }
    }

    companion object {
        fun create(context: Context, database: EvoDatabase) = RoomReadingRepository(database) {
            withContext(Dispatchers.IO) {
                context.assets.open("reading/pack.json").bufferedReader(Charsets.UTF_8).use { EvoJson.decodeFromString<ReadingPack>(it.readText()) }
            }
        }
    }
}
