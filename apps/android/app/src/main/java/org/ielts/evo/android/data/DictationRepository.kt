package org.ielts.evo.android.data

import androidx.room.*
import java.time.Instant
import java.util.UUID
import kotlin.random.Random
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.domain.*

@Entity(tableName = "dictation_drafts")
data class DictationDraftEntity(@PrimaryKey val id: String, val revision: Long, val updatedAt: String, val draftJson: String) {
    fun model() = EvoJson.decodeFromString<DictationDraft>(draftJson).also {
        it.validate(); require(id == it.id && revision == it.revision && updatedAt == it.updatedAt)
    }
    companion object {
        fun from(value: DictationDraft) = value.also { it.validate() }.let {
            DictationDraftEntity(it.id, it.revision, it.updatedAt, EvoJson.encodeToString(it))
        }
    }
}

@Entity(tableName = "dictation_attempts")
data class DictationAttemptEntity(@PrimaryKey val id: String, val submittedAt: String, val correct: Int,
    val total: Int, val durationMs: Long, val attemptJson: String) {
    fun model() = EvoJson.decodeFromString<DictationAttempt>(attemptJson).also {
        it.validate(); require(id == it.id && submittedAt == it.submittedAt && correct == it.correct &&
            total == it.total && durationMs == it.draft.durationMs)
    }
    companion object {
        fun from(value: DictationAttempt) = value.also { it.validate() }.let {
            DictationAttemptEntity(it.id, it.submittedAt, it.correct, it.total, it.draft.durationMs, EvoJson.encodeToString(it))
        }
    }
}

@Dao
interface DictationDao {
    @Query("SELECT * FROM dictation_drafts ORDER BY updatedAt DESC, id") fun observeDrafts(): Flow<List<DictationDraftEntity>>
    @Query("SELECT * FROM dictation_attempts ORDER BY submittedAt DESC, id") fun observeAttempts(): Flow<List<DictationAttemptEntity>>
    @Query("SELECT * FROM dictation_drafts ORDER BY id") suspend fun drafts(): List<DictationDraftEntity>
    @Query("SELECT * FROM dictation_attempts ORDER BY id") suspend fun attempts(): List<DictationAttemptEntity>
    @Query("SELECT * FROM dictation_drafts WHERE id=:id") suspend fun draft(id: String): DictationDraftEntity?
    @Query("SELECT * FROM dictation_attempts WHERE id=:id") suspend fun attempt(id: String): DictationAttemptEntity?
    @Insert(onConflict = OnConflictStrategy.ABORT) suspend fun insertDraft(value: DictationDraftEntity)
    @Insert(onConflict = OnConflictStrategy.ABORT) suspend fun insertAttempt(value: DictationAttemptEntity)
    @Query("UPDATE dictation_drafts SET revision=:revision, updatedAt=:updatedAt, draftJson=:json WHERE id=:id AND revision=:previous")
    suspend fun updateDraft(id: String, previous: Long, revision: Long, updatedAt: String, json: String): Int
    @Query("DELETE FROM dictation_drafts WHERE id=:id") suspend fun deleteDraft(id: String): Int
    @Query("DELETE FROM dictation_attempts WHERE id=:id") suspend fun deleteAttempt(id: String): Int
    @Query("DELETE FROM dictation_drafts") suspend fun clearDrafts()
    @Query("DELETE FROM dictation_attempts") suspend fun clearAttempts()
}

data class DictationSubmission(val draft: DictationDraft? = null, val attempt: DictationAttempt? = null)
class ChangedDictationSelection : IllegalStateException("Vocabulary changed; refresh the selection")

interface DictationRepository {
    val drafts: Flow<List<DictationDraft>>
    val attempts: Flow<List<DictationAttempt>>
    suspend fun create(selected: List<VocabularyEntry>, voice: DictationVoice, count: Int?, generation: Long): DictationDraft
    suspend fun load(id: String): DictationDraft
    suspend fun save(draft: DictationDraft, generation: Long)
    suspend fun submit(draft: DictationDraft, unknown: Boolean, generation: Long): DictationSubmission
    suspend fun deleteDraft(original: DictationDraft, generation: Long)
    suspend fun deleteAttempt(id: String, generation: Long)
}

class RoomDictationRepository(private val database: EvoDatabase, private val random: Random = Random.Default) : DictationRepository {
    private val dao = database.dictationDao()
    override val drafts = dao.observeDrafts().map { rows -> rows.map { it.model() }
        .sortedWith(compareByDescending<DictationDraft> { Instant.parse(it.updatedAt) }.thenBy { it.id }) }
    override val attempts = dao.observeAttempts().map { rows -> rows.map { it.model() }
        .sortedWith(compareByDescending<DictationAttempt> { Instant.parse(it.submittedAt) }.thenBy { it.id }) }

    override suspend fun create(selected: List<VocabularyEntry>, voice: DictationVoice, count: Int?, generation: Long) =
        database.operations.write(generation) { database.withTransaction {
            selected.forEach { if (database.vocabularyDao().get(it.id)?.model() != it) throw ChangedDictationSelection() }
            if (count != null && database.vocabularyDao().backup().map { it.model() }.toSet() != selected.toSet())
                throw ChangedDictationSelection()
            val items = DictationSelection.items(selected, count, random)
            val now = Instant.now().toString()
            val value = DictationDraft(UUID.randomUUID().toString(), items, items.map { DictationProgress() }, voice, now, now)
            check(dao.attempt(value.id) == null)
            dao.insertDraft(DictationDraftEntity.from(value)); value
        } }

    override suspend fun load(id: String) = requireNotNull(dao.draft(id)) { "Round was removed or completed" }.model()

    override suspend fun save(draft: DictationDraft, generation: Long) = database.operations.write(generation) { database.withTransaction {
        draft.validate()
        val previous = load(draft.id)
        if (previous == draft) return@withTransaction
        require(draft.revision > previous.revision && Instant.parse(draft.updatedAt) >= Instant.parse(previous.updatedAt))
        require(draft.createdAt == previous.createdAt && draft.items == previous.items && draft.policyVersion == previous.policyVersion)
        require(draft.durationMs >= previous.durationMs)
        require(draft.index == previous.index || (previous.feedback && draft.index == previous.index + 1))
        previous.progress.forEachIndexed { index, value ->
            val changed = draft.progress[index]
            require(changed.answer == value.answer) { "Answers may only change through submission" }
            if (value.answer != null) require(changed == value)
            require(changed.plays >= value.plays)
            if (changed.plays == value.plays) require(changed.voice == value.voice)
        }
        update(previous, draft)
    } }

    override suspend fun submit(draft: DictationDraft, unknown: Boolean, generation: Long) = database.operations.write(generation) { database.withTransaction {
        dao.attempt(draft.id)?.let { return@withTransaction DictationSubmission(attempt = it.model()) }
        val current = load(draft.id)
        if (current.index == draft.index && current.feedback) return@withTransaction DictationSubmission(draft = current)
        require(current == draft) { "Round changed; reopen it before submitting" }
        val answered = current.answered(unknown)
        if (answered.complete) {
            val result = DictationAttempt(answered.id, answered.updatedAt, answered)
            dao.insertAttempt(DictationAttemptEntity.from(result))
            check(dao.deleteDraft(answered.id) == 1)
            DictationSubmission(attempt = result)
        } else {
            update(current, answered)
            DictationSubmission(draft = answered)
        }
    } }

    override suspend fun deleteDraft(original: DictationDraft, generation: Long) = database.operations.write(generation) { database.withTransaction {
        val current = dao.draft(original.id)?.model() ?: return@withTransaction
        require(current == original) { "Round changed; reopen it before deleting" }
        check(dao.deleteDraft(original.id) == 1)
    } }
    override suspend fun deleteAttempt(id: String, generation: Long) {
        database.operations.write(generation) { dao.deleteAttempt(id) }
    }
    private suspend fun update(previous: DictationDraft, next: DictationDraft) {
        val row = DictationDraftEntity.from(next)
        check(dao.updateDraft(row.id, previous.revision, row.revision, row.updatedAt, row.draftJson) == 1)
    }
}
