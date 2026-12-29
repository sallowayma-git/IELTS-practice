package org.ielts.evo.android.data

import androidx.room.*
import androidx.room.withTransaction
import java.time.Instant
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.domain.*

@Entity(tableName = "vocabulary_entries", indices = [Index(value = ["identity"], unique = true)])
data class VocabularyEntity(@PrimaryKey val id: String, val identity: String, val createdAt: String,
    val updatedAt: String, val revision: Long, val entryJson: String) {
    fun model(): VocabularyEntry = EvoJson.decodeFromString<VocabularyEntry>(entryJson).also {
        it.validate()
        require(id == it.id && identity == it.identity && createdAt == it.createdAt && updatedAt == it.updatedAt && revision == it.revision)
    }
    companion object {
        fun from(entry: VocabularyEntry) = entry.also { it.validate() }.let {
            VocabularyEntity(it.id, it.identity, it.createdAt, it.updatedAt, it.revision, EvoJson.encodeToString(it))
        }
    }
}

@Dao
interface VocabularyDao {
    @Query("SELECT * FROM vocabulary_entries ORDER BY createdAt DESC, id")
    fun observe(): Flow<List<VocabularyEntity>>
    @Query("SELECT * FROM vocabulary_entries ORDER BY id")
    suspend fun backup(): List<VocabularyEntity>
    @Query("SELECT * FROM vocabulary_entries WHERE id=:id")
    suspend fun get(id: String): VocabularyEntity?
    @Query("SELECT * FROM vocabulary_entries WHERE identity=:identity")
    suspend fun find(identity: String): VocabularyEntity?
    @Insert(onConflict = OnConflictStrategy.ABORT)
    suspend fun insert(entry: VocabularyEntity)
    @Update(onConflict = OnConflictStrategy.ABORT)
    suspend fun update(entry: VocabularyEntity): Int
    @Query("DELETE FROM vocabulary_entries WHERE id=:id AND revision=:revision")
    suspend fun delete(id: String, revision: Long): Int
    @Query("DELETE FROM vocabulary_entries")
    suspend fun clear()
}

class DuplicateVocabulary(val existing: VocabularyEntry) : IllegalArgumentException("This word and definition are already saved")

interface VocabularyRepository {
    val entries: Flow<List<VocabularyEntry>>
    suspend fun get(id: String): VocabularyEntry
    suspend fun collect(entry: VocabularyEntry, generation: Long): VocabularyEntry
    suspend fun update(original: VocabularyEntry, word: String, meaning: String, note: String, generation: Long): VocabularyEntry
    suspend fun delete(original: VocabularyEntry, generation: Long)
}

class RoomVocabularyRepository(private val database: EvoDatabase) : VocabularyRepository {
    private val dao = database.vocabularyDao()
    override val entries = dao.observe().map { rows -> rows.map { it.model() }
        .sortedWith(compareByDescending<VocabularyEntry> { Instant.parse(it.createdAt) }.thenBy { it.id }) }
    override suspend fun get(id: String) = requireNotNull(dao.get(id)) { "Vocabulary was removed" }.model()

    override suspend fun collect(entry: VocabularyEntry, generation: Long): VocabularyEntry = database.operations.write(generation) { database.withTransaction {
        entry.validate(); require(entry.revision == 0L)
        val previous = dao.find(entry.identity)?.model()
        if (previous == null) {
            require(dao.get(entry.id) == null) { "This collection identity was already used" }
            dao.insert(VocabularyEntity.from(entry)); return@withTransaction entry
        }
        val contexts = previous.contexts.associateBy { it.identity }.toMutableMap()
        entry.contexts.forEach { context ->
            contexts[context.identity]?.let { require(it == context) { "Source context has changed" } }
            contexts[context.identity] = context
        }
        val merged = previous.copy(contexts = contexts.values.toList(), dictionary = previous.dictionary ?: entry.dictionary)
        if (merged == previous) return@withTransaction previous
        val updated = merged.copy(revision = Math.addExact(previous.revision, 1), updatedAt = now(previous))
        check(dao.update(VocabularyEntity.from(updated)) == 1)
        updated
    } }

    override suspend fun update(original: VocabularyEntry, word: String, meaning: String, note: String, generation: Long): VocabularyEntry =
        database.operations.write(generation) { database.withTransaction {
            val current = get(original.id)
            require(current == original) { "Vocabulary changed; reopen it before editing" }
            require(original.dictionary == null || word == original.word) { "A dictionary headword cannot be rewritten" }
            val next = current.copy(word = word, meaning = meaning, note = note, revision = Math.addExact(current.revision, 1), updatedAt = now(current))
            next.validate()
            dao.find(next.identity)?.model()?.takeIf { it.id != current.id }?.let { throw DuplicateVocabulary(it) }
            check(dao.update(VocabularyEntity.from(next)) == 1)
            next
        } }

    override suspend fun delete(original: VocabularyEntry, generation: Long) = database.operations.write(generation) { database.withTransaction {
        val current = dao.get(original.id)?.model() ?: return@withTransaction
        require(current == original) { "Vocabulary changed; reopen it before deleting" }
        check(dao.delete(original.id, original.revision) == 1)
    } }
    private fun now(previous: VocabularyEntry) = maxOf(Instant.now(), Instant.parse(previous.updatedAt)).toString()
}
