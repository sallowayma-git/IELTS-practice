package org.ielts.evo.android.data

import java.io.File
import java.io.FileOutputStream
import java.nio.file.Files
import java.nio.file.StandardCopyOption
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import org.ielts.evo.android.domain.*

@Serializable
data class RestoreOperationRecord(val id: String, val before: String, val after: String? = null, val fingerprintVersion: Int = 1)

interface RestoreJournal {
    suspend fun read(): RestoreOperationRecord?
    suspend fun begin(record: RestoreOperationRecord)
    suspend fun clear()
}

/** Private operation metadata only; no answers, snapshots, URI or display preferences. */
class FileRestoreJournal(private val file: File) : RestoreJournal {
    override suspend fun read(): RestoreOperationRecord? = withContext(Dispatchers.IO) {
        if (!file.exists()) null else {
            check(file.length() <= 4096)
            EvoJson.decodeFromString<RestoreOperationRecord>(file.readText()).also {
                require(it.fingerprintVersion in 1..6)
                require(it.id.isNotBlank() && listOfNotNull(it.before, it.after).all { value -> value.matches(Regex("[0-9a-f]{64}")) })
            }
        }
    }
    override suspend fun begin(record: RestoreOperationRecord) = withContext(Dispatchers.IO) {
        val parent = requireNotNull(file.parentFile)
        check(parent.isDirectory || parent.mkdirs())
        val temporary = File(parent, file.name + ".tmp")
        FileOutputStream(temporary).use { stream ->
            stream.write(EvoJson.encodeToString(record).toByteArray(Charsets.UTF_8)); stream.fd.sync()
        }
        Files.move(temporary.toPath(), file.toPath(), StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING)
        Unit
    }
    override suspend fun clear() = withContext(Dispatchers.IO) {
        check(!file.exists() || file.delete())
        val temporary = File(file.parentFile, file.name + ".tmp")
        check(!temporary.exists() || temporary.delete())
    }
}
