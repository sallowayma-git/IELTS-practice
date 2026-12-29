package org.ielts.evo.android.data

import android.content.Context
import android.database.Cursor
import android.database.sqlite.SQLiteDatabase
import java.io.File
import java.io.InputStream
import java.security.MessageDigest
import java.util.zip.GZIPInputStream
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.*
import org.ielts.evo.android.domain.*

enum class DictionaryResourceState { UNINITIALIZED, LOADING, READY, UNAVAILABLE }
data class DictionaryLookup(val query: String, val exact: DictionaryEntry? = null,
    val candidates: List<DictionaryEntry> = emptyList(), val suggestions: List<DictionaryEntry> = emptyList(), val available: Boolean = true)

interface DictionaryRepository {
    val state: StateFlow<DictionaryResourceState>
    suspend fun initialize(): Boolean
    suspend fun lookup(query: String): DictionaryLookup
}

/** A private, rebuildable read-only resource, separate from the Room learning database. */
class AssetDictionaryRepository(
    private val directory: File, private val resource: (String) -> InputStream,
) : DictionaryRepository, AutoCloseable {
    constructor(context: Context) : this(File(context.noBackupFilesDir, "dictionary"), { context.assets.open("dictionary/$it") })
    private val mutex = Mutex()
    private var database: SQLiteDatabase? = null
    private val mutableState = MutableStateFlow(DictionaryResourceState.UNINITIALIZED)
    override val state = mutableState.asStateFlow()

    override suspend fun initialize(): Boolean = withContext(Dispatchers.IO) { mutex.withLock { open() } }

    private fun open(): Boolean {
        if (database?.isOpen == true) return true
        mutableState.value = DictionaryResourceState.LOADING
        val staged = File(directory, "install.tmp")
        return try {
            val inventory = resource("inventory.json").bufferedReader().use { EvoJson.parseToJsonElement(it.readText()).jsonObject }
            require(inventory.getValue("schemaVersion").jsonPrimitive.int == 1)
            val digest = inventory.getValue("databaseSha256").jsonPrimitive.content
            val bytes = inventory.getValue("databaseBytes").jsonPrimitive.long
            require(digest.matches(Regex("[a-f0-9]{64}")) && bytes in 1..256L * 1024 * 1024)
            check(directory.isDirectory || directory.mkdirs())
            if (staged.exists()) check(staged.delete())
            val target = File(directory, "$digest.db")
            if (!target.isFile || target.length() != bytes || fileHash(target) != digest) {
                if (target.exists()) check(target.delete())
                val actual = MessageDigest.getInstance("SHA-256")
                GZIPInputStream(resource("ecdict.db.gz")).use { input -> staged.outputStream().use { output ->
                    val buffer = ByteArray(64 * 1024)
                    var total = 0L
                    while (true) {
                        val count = input.read(buffer)
                        if (count < 0) break
                        total += count; require(total <= bytes)
                        actual.update(buffer, 0, count); output.write(buffer, 0, count)
                    }
                    require(total == bytes && hex(actual.digest()) == digest)
                    output.fd.sync()
                } }
                check(staged.renameTo(target))
            }
            val opened = SQLiteDatabase.openDatabase(target.path, null, SQLiteDatabase.OPEN_READONLY)
            try {
                require(opened.version == 1)
                opened.rawQuery("SELECT COUNT(*) FROM entries", null).use { cursor ->
                    require(cursor.moveToFirst() && cursor.getLong(0) == inventory.getValue("rows").jsonPrimitive.long)
                }
            } catch (failure: Exception) { opened.close(); throw failure }
            database = opened
            directory.listFiles()?.filter { it.name.endsWith(".db") && it != target }?.forEach { it.delete() }
            mutableState.value = DictionaryResourceState.READY
            true
        } catch (cancelled: CancellationException) {
            staged.delete(); mutableState.value = DictionaryResourceState.UNINITIALIZED; throw cancelled
        } catch (_: Exception) {
            staged.delete(); mutableState.value = DictionaryResourceState.UNAVAILABLE; false
        }
    }

    override suspend fun lookup(query: String): DictionaryLookup = withContext(Dispatchers.IO) { mutex.withLock {
        val key = VocabularyText.word(query)
        if (!open()) return@withLock DictionaryLookup(query, available = false)
        if (key.isBlank()) return@withLock DictionaryLookup(query)
        try {
            val db = requireNotNull(database)
            val exact = db.rawQuery("SELECT * FROM entries WHERE key=?", arrayOf(key)).use { if (it.moveToFirst()) entry(it) else null }
            val candidates = db.rawQuery("SELECT e.* FROM aliases a JOIN entries e ON e.key=a.target WHERE a.form=? AND e.key<>? ORDER BY e.key LIMIT 20",
                arrayOf(key, key)).use(::entries)
            val suggestions = db.rawQuery("SELECT * FROM entries WHERE key>=? AND key<? ORDER BY key LIMIT 20",
                arrayOf(key, key + String(Character.toChars(0x10ffff)))).use(::entries)
            DictionaryLookup(query, exact, candidates, suggestions)
        } catch (cancelled: CancellationException) { throw cancelled }
        catch (_: Exception) { database?.close(); database = null; mutableState.value = DictionaryResourceState.UNAVAILABLE; DictionaryLookup(query, available = false) }
    } }

    private fun entry(cursor: Cursor) = DictionaryEntry(cursor.getString(0), cursor.getString(1), cursor.getString(2),
        cursor.getString(3), cursor.getString(4), cursor.getString(5)).also { it.validate() }
    private fun entries(cursor: Cursor) = buildList { while (cursor.moveToNext()) add(entry(cursor)) }
    private fun hex(bytes: ByteArray) = bytes.joinToString("") { "%02x".format(it.toInt() and 255) }
    private fun fileHash(file: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { input -> val buffer = ByteArray(64 * 1024); while (true) {
            val count = input.read(buffer); if (count < 0) break; digest.update(buffer, 0, count)
        } }
        return hex(digest.digest())
    }
    override fun close() { database?.close(); database = null; mutableState.value = DictionaryResourceState.UNINITIALIZED }
}
