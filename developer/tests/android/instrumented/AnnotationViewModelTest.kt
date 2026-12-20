package org.ielts.evo.android

import androidx.lifecycle.ViewModelProvider
import androidx.lifecycle.ViewModelStore
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.*
import org.ielts.evo.android.data.AnnotationRepository
import org.ielts.evo.android.domain.*
import org.ielts.evo.android.ui.AnnotationViewModel
import org.junit.Assert.*
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class AnnotationViewModelTest {
    private class Repository : AnnotationRepository {
        val asset = ReadingAsset(1, "test", "Title", "P1", "high", SourceInfo("commit", "path", "hash"), listOf(ContentBlock(text = "One two three")), emptyList())
        val rows = mutableMapOf<String, MutableStateFlow<List<PassageAnnotation>>>()
        val snapshots = mutableMapOf<String, ReadingAsset>()
        val versionRows = MutableStateFlow(emptyList<AnnotationVersion>())
        var fail = false
        var gate: CompletableDeferred<Unit>? = null
        var creates = 0
        override fun annotations(versionId: String) = rows.getOrPut(versionId) { MutableStateFlow(emptyList()) }
        override fun versions(assetId: String) = versionRows
        override suspend fun versionAsset(versionId: String) = snapshots.getValue(versionId)
        override suspend fun create(asset: ReadingAsset, anchor: AnnotationAnchor, note: String, id: String): PassageAnnotation {
            creates++; gate?.await()
            if (fail) error("Simulated write failure")
            val version = AnnotationContent.versionId(asset)
            val flow = annotations(version)
            flow.value.singleOrNull { it.anchor == anchor }?.let { return it }
            val row = PassageAnnotation(id, version, anchor, note, "2026-12-20T00:00:00Z", "2026-12-20T00:00:00Z")
            snapshots[version] = asset
            flow.value += row
            versionRows.value = snapshots.map { (key, value) -> AnnotationVersion(key, value.id, value.title, row.createdAt, annotations(key).value.size) }
            return row
        }
        override suspend fun update(annotation: PassageAnnotation, note: String): PassageAnnotation {
            if (fail) error("Simulated write failure")
            val updated = annotation.copy(note = note, revision = annotation.revision + 1)
            annotations(annotation.versionId).let { it.value = it.value.map { row -> if (row.id == annotation.id) updated else row } }
            return updated
        }
        override suspend fun delete(annotation: PassageAnnotation) {
            if (fail) error("Simulated write failure")
            annotations(annotation.versionId).let { it.value = it.value.filterNot { row -> row.id == annotation.id } }
        }
    }

    @Test fun failedCreateEditAndDeleteRetainInputAndCommitOnlyOnceOnRetry() = runTest {
        Dispatchers.setMain(StandardTestDispatcher(testScheduler))
        val store = ViewModelStore()
        try {
            val repo = Repository()
            val model = ViewModelProvider(store, AnnotationViewModel.Factory(repo))[AnnotationViewModel::class.java]
            model.bind(repo.asset); runCurrent()
            model.select(repo.asset, 0, 0, 3); model.note("unsaved")
            val id = model.state.value.editor!!.id
            repo.fail = true
            model.save(); runCurrent()
            assertEquals("unsaved", model.state.value.editor!!.note)
            assertNotNull(model.state.value.error)
            assertNull(model.state.value.notice)
            assertTrue(model.state.value.annotations.isEmpty())
            repo.fail = false
            repo.gate = CompletableDeferred()
            model.save(); runCurrent()
            model.save(); runCurrent()
            assertTrue(model.state.value.busy)
            assertEquals(2, repo.creates)
            repo.gate!!.complete(Unit); runCurrent()
            assertNull(model.state.value.editor)
            assertEquals(id, model.state.value.annotations.single().id)
            model.select(repo.asset, 0, 0, 3)
            assertEquals(id, model.state.value.editor!!.original!!.id)
            model.note("edited")
            repo.fail = true
            model.save(); runCurrent()
            assertEquals("edited", model.state.value.editor!!.note)
            assertEquals("unsaved", model.state.value.annotations.single().note)
            repo.fail = false
            model.save(); runCurrent()
            val edited = model.state.value.annotations.single()
            assertEquals("edited", edited.note)
            model.requestDelete(edited)
            repo.fail = true
            model.delete(); runCurrent()
            assertEquals(edited, model.state.value.deleting)
            assertEquals(edited, model.state.value.annotations.single())
            repo.fail = false
            model.delete(); runCurrent()
            assertNull(model.state.value.deleting)
            assertTrue(model.state.value.annotations.isEmpty())
        } finally { store.clear(); runCurrent(); Dispatchers.resetMain() }
    }

    @Test fun archivedEditingAndDiscardKeepTheCurrentReadingVersion() = runTest {
        Dispatchers.setMain(StandardTestDispatcher(testScheduler))
        val store = ViewModelStore()
        try {
            val repo = Repository()
            val old = repo.asset.copy(passage = listOf(ContentBlock(text = "Old passage")))
            val saved = repo.create(old, AnnotationContent.anchor(old, 0, 0, 3), "old note", "old")
            val model = ViewModelProvider(store, AnnotationViewModel.Factory(repo))[AnnotationViewModel::class.java]
            model.bind(repo.asset); runCurrent()
            model.openPanel(); model.chooseVersion(saved.versionId); runCurrent()
            assertEquals(repo.asset, model.state.value.rootAsset)
            assertEquals(old, model.state.value.asset)
            assertTrue(model.state.value.showArchivedPassage)
            model.edit(saved); model.note("changed")
            model.requestClose()
            assertTrue(model.state.value.confirmDiscard)
            model.keepEditing()
            assertEquals("changed", model.state.value.editor!!.note)
            model.requestClose(); model.discard()
            assertNull(model.state.value.editor)
            assertEquals("old note", model.state.value.annotations.single().note)
            model.edit(saved); model.note("archived edit"); model.save(); runCurrent()
            assertEquals("archived edit", model.state.value.annotations.single().note)
            model.requestClose(); runCurrent()
            assertEquals(repo.asset, model.state.value.asset)
            assertTrue(model.state.value.annotations.isEmpty())
            assertEquals("archived edit", repo.annotations(saved.versionId).value.single().note)
        } finally { store.clear(); runCurrent(); Dispatchers.resetMain() }
    }
}
