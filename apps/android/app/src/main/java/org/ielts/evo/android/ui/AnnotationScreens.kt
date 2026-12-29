package org.ielts.evo.android.ui

import android.content.Context
import android.graphics.Typeface
import android.text.Selection
import android.text.Spannable
import android.text.SpannableString
import android.text.Spanned
import android.text.style.BackgroundColorSpan
import android.text.style.ForegroundColorSpan
import android.text.style.StyleSpan
import android.util.TypedValue
import android.view.ActionMode
import android.view.Menu
import android.view.MenuItem
import android.widget.TextView
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import org.ielts.evo.android.domain.*

/** Uses the platform's selection, handles and copy menu without an editable field. */
class AnnotationTextView(context: Context) : TextView(context) {
    var boundKey: String? = null
    var rendered: Any? = null
    var onAnnotate: ((Int, Int) -> Unit)? = null
    var onLookup: ((Int, Int) -> Unit)? = null
    private var selectionMode: ActionMode? = null

    init {
        setTextIsSelectable(true)
        includeFontPadding = false
        setPadding(0, 0, 0, 0)
        customSelectionActionModeCallback = object : ActionMode.Callback {
            override fun onCreateActionMode(mode: ActionMode, menu: Menu): Boolean {
                selectionMode = mode
                menu.add(Menu.NONE, ANNOTATE, Menu.NONE, "添加批注").setShowAsAction(MenuItem.SHOW_AS_ACTION_IF_ROOM)
                menu.add(Menu.NONE, LOOKUP, Menu.NONE, "查词").setShowAsAction(MenuItem.SHOW_AS_ACTION_IF_ROOM)
                return true
            }
            override fun onPrepareActionMode(mode: ActionMode, menu: Menu): Boolean {
                menu.findItem(ANNOTATE)?.isEnabled = onAnnotate != null && selectionStart != selectionEnd
                menu.findItem(LOOKUP)?.isEnabled = onLookup != null && selectionStart != selectionEnd
                return true
            }
            override fun onActionItemClicked(mode: ActionMode, item: MenuItem): Boolean {
                if (item.itemId != ANNOTATE && item.itemId != LOOKUP) return false
                val start = selectionStart
                val end = selectionEnd
                (if (item.itemId == LOOKUP) onLookup else onAnnotate)?.invoke(start, end)
                mode.finish()
                return true
            }
            override fun onDestroyActionMode(mode: ActionMode) { selectionMode = null }
        }
    }

    fun resetSelection() {
        selectionMode?.finish()
        (text as? Spannable)?.let(Selection::removeSelection)
        clearFocus()
        boundKey = null
        rendered = null
        onAnnotate = null
        onLookup = null
    }

    companion object { private const val ANNOTATE = 0x45564f; private const val LOOKUP = 0x455650 }
}

private data class PassageTextStyle(
    val block: ContentBlock, val anchors: List<AnnotationAnchor>, val color: Int,
    val highlight: Int, val highlightText: Int, val selection: Int, val fontPx: Float, val linePx: Float,
)

@Composable
fun AnnotatedPassagePane(asset: ReadingAsset, list: LazyListState, model: AnnotationViewModel, modifier: Modifier = Modifier, archived: Boolean = false) {
    val vocabulary = LocalVocabulary.current
    val state by model.state.collectAsStateWithLifecycle()
    val versionId = remember(asset) { AnnotationContent.versionId(asset) }
    val notes = if (state.versionId == versionId) state.annotations else emptyList()
    val views = remember(versionId) { mutableMapOf<Int, AnnotationTextView>() }
    val jump = state.jump?.takeIf { it.versionId == versionId }
    LaunchedEffect(jump?.serial) {
        if (jump != null) {
            list.scrollToItem(jump.anchor.blockIndex)
            // A lazy item must be measured before converting its UTF-16 offset into a line.
            repeat(3) { withFrameNanos { } }
            views[jump.anchor.blockIndex]?.let { view ->
                view.layout?.let { layout ->
                    val offset = layout.getLineTop(layout.getLineForOffset(jump.anchor.start))
                    list.scrollToItem(jump.anchor.blockIndex, offset)
                }
            }
            model.consumeJump(jump.serial)
        }
    }
    Column(modifier) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = if (archived) model::showList else model::openPanel,
                modifier = Modifier.testTag(if (archived) "archived-annotations-open" else "annotations-open")) {
                Text("批注（${notes.size}）")
            }
            state.notice?.let { Text(it, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.primary) }
        }
        LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag(if (archived) "archived-passage-list" else "passage-list"), state = list,
            contentPadding = PaddingValues(24.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            itemsIndexed(asset.passage, key = { index, _ -> "$versionId:$index" }) { index, block ->
                val typography = if (block.kind == "heading") MaterialTheme.typography.titleMedium else MaterialTheme.typography.bodyLarge
                val density = LocalDensity.current
                val style = PassageTextStyle(block, notes.filter { it.anchor.blockIndex == index }.map { it.anchor },
                    MaterialTheme.colorScheme.onSurface.toArgb(), MaterialTheme.colorScheme.secondaryContainer.toArgb(),
                    MaterialTheme.colorScheme.onSecondaryContainer.toArgb(), MaterialTheme.colorScheme.primary.copy(alpha = .35f).toArgb(),
                    with(density) { typography.fontSize.toPx() }, with(density) { (if (block.kind == "heading") typography.lineHeight else 29.sp).toPx() })
                AndroidView(
                    factory = { context -> AnnotationTextView(context) },
                    modifier = Modifier.fillMaxWidth().testTag("passage-block-$index"),
                    onReset = { view -> views.entries.removeAll { it.value === view }; view.resetSelection() },
                    onRelease = { view -> views.entries.removeAll { it.value === view }; view.resetSelection() },
                    update = { view ->
                        val key = "$versionId:$index"
                        if (view.boundKey != key) view.resetSelection()
                        view.boundKey = key
                        view.tag = "native-passage-block-$index"
                        views[index] = view
                        view.onAnnotate = if (state.loaded && !state.busy && state.versionId == versionId)
                            { start, end -> model.select(asset, index, start, end) } else null
                        view.onLookup = vocabulary?.let { vm -> { start, end -> vm.select(asset, index, start, end) } }
                        if (view.rendered != style) {
                            val selectionStart = view.selectionStart
                            val selectionEnd = view.selectionEnd
                            val text = SpannableString(block.text)
                            block.spans.forEach { span ->
                                val face = when { span.bold && span.italic -> Typeface.BOLD_ITALIC; span.bold -> Typeface.BOLD; else -> Typeface.ITALIC }
                                if (span.bold || span.italic) text.setSpan(StyleSpan(face), span.start, span.end, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                            }
                            style.anchors.forEach { anchor ->
                                if (runCatching { AnnotationContent.validate(asset, anchor) }.isSuccess) {
                                    text.setSpan(BackgroundColorSpan(style.highlight), anchor.start, anchor.end, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                                    text.setSpan(ForegroundColorSpan(style.highlightText), anchor.start, anchor.end, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                                }
                            }
                            view.typeface = if (block.kind == "heading") Typeface.create("sans-serif-medium", Typeface.NORMAL) else Typeface.create("serif", Typeface.NORMAL)
                            view.setTextSize(TypedValue.COMPLEX_UNIT_PX, style.fontPx)
                            view.setLineSpacing(maxOf(0f, style.linePx - (view.paint.fontMetrics.descent - view.paint.fontMetrics.ascent)), 1f)
                            view.setTextColor(style.color)
                            view.highlightColor = style.selection
                            view.setText(text, TextView.BufferType.SPANNABLE)
                            if (selectionStart >= 0 && selectionEnd >= 0 && selectionEnd <= text.length && selectionStart <= text.length)
                                Selection.setSelection(view.text as Spannable, selectionStart, selectionEnd)
                            view.rendered = style
                        }
                    },
                )
            }
            item { Spacer(Modifier.height(24.dp)) }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun AnnotationDialogs(model: AnnotationViewModel) {
    val state by model.state.collectAsStateWithLifecycle()
    val asset = state.asset ?: return
    val editor = state.editor
    if (state.panelOpen || editor != null) {
        Dialog(onDismissRequest = model::requestClose, properties = DialogProperties(
            usePlatformDefaultWidth = false, decorFitsSystemWindows = false, dismissOnClickOutside = false, dismissOnBackPress = !state.busy,
        )) {
            BoxWithConstraints(Modifier.fillMaxSize().background(Color.Black.copy(alpha = .32f)).safeDrawingPadding().imePadding(), contentAlignment = Alignment.Center) {
                val shortEditor = editor != null && maxHeight < 240.dp
                val wide = LocalConfiguration.current.smallestScreenWidthDp >= 600
                val size = if (wide) Modifier.widthIn(max = 640.dp).fillMaxWidth().fillMaxHeight(.92f) else Modifier.fillMaxSize()
                Surface(size,
                    shape = RoundedCornerShape(if (wide) 20.dp else 0.dp), color = MaterialTheme.colorScheme.surface) {
                    Column(Modifier.fillMaxSize().padding(horizontal = 16.dp, vertical = if (shortEditor) 4.dp else 16.dp).testTag("annotation-dialog")) {
                        FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                            if (!shortEditor) Text(if (editor != null) "${if (editor.original == null) "添加" else "编辑"}批注" else if (state.showArchivedPassage) "其他版本原文" else "本篇批注",
                                style = MaterialTheme.typography.titleLarge, modifier = Modifier.padding(vertical = 12.dp))
                            if (editor != null) {
                                Button(onClick = { model.save() }, enabled = !state.busy, modifier = Modifier.testTag("annotation-save")) { Text("保存批注") }
                                editor.original?.let { original ->
                                    TextButton(onClick = { model.requestDelete(original) }, enabled = !state.busy, modifier = Modifier.testTag("annotation-delete")) { Text("删除批注") }
                                }
                            }
                            TextButton(onClick = model::requestClose, enabled = !state.busy, modifier = Modifier.testTag("annotations-close")) { Text(if (editor != null) "取消" else "关闭") }
                        }
                        if (state.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                        if (editor != null) {
                            Column(Modifier.weight(1f).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                                Text(editor.anchor.quote, color = MaterialTheme.colorScheme.onSecondaryContainer,
                                    modifier = Modifier.fillMaxWidth().background(MaterialTheme.colorScheme.secondaryContainer, RoundedCornerShape(8.dp)).padding(12.dp).testTag("annotation-quote"))
                                Text("笔记可留空，仅保留高亮。", style = MaterialTheme.typography.bodySmall)
                                OutlinedTextField(editor.note, model::note, enabled = !state.busy, label = { Text("笔记") },
                                    modifier = Modifier.fillMaxWidth().testTag("annotation-note"), minLines = if (shortEditor) 1 else 3, maxLines = 8)
                                state.error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("annotation-error")) }
                            }
                        } else if (state.showArchivedPassage) {
                            Text(asset.title, style = MaterialTheme.typography.titleMedium)
                            Text("此原文与当前阅读版本不同；批注单独保存。", style = MaterialTheme.typography.bodySmall)
                            AnnotatedPassagePane(asset, rememberLazyListState(), model, Modifier.weight(1f), archived = true)
                        } else {
                            val root = state.rootAsset!!
                            val rootVersion = remember(root) { AnnotationContent.versionId(root) }
                            LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("annotations-list"), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                                item {
                                    Text(if (state.versionId == rootVersion) "当前原文" else "其他版本的批注", style = MaterialTheme.typography.titleMedium)
                                    if (state.versionId != rootVersion) TextButton(onClick = { model.chooseVersion(rootVersion) }, enabled = !state.busy) { Text("返回当前原文") }
                                    var versionsOpen by remember { mutableStateOf(false) }
                                    val others = state.versions.filter { it.id != state.versionId }
                                    if (others.isNotEmpty()) {
                                        TextButton(onClick = { versionsOpen = !versionsOpen }, modifier = Modifier.testTag("annotation-versions")) { Text("查看其他版本（${others.size}）") }
                                        if (versionsOpen) others.forEach { version ->
                                            TextButton(onClick = { model.chooseVersion(version.id) }, enabled = !state.busy,
                                                modifier = Modifier.testTag("annotation-version-${version.id}")) {
                                                Text("${if (version.id == rootVersion) "当前原文" else version.title} · ${dateLabel(version.createdAt)} · ${version.count} 条批注")
                                            }
                                        }
                                    }
                                    state.error?.let {
                                        Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("annotation-error"))
                                        TextButton(onClick = model::retryLoad, enabled = !state.busy) { Text("重新读取") }
                                    }
                                    if (!state.loaded && state.error == null) Text("正在读取批注…")
                                    else if (state.loaded && state.annotations.isEmpty()) Text("暂无批注。长按原文选择词句，再选择“添加批注”。")
                                    state.notice?.let { Text(it, color = MaterialTheme.colorScheme.primary) }
                                }
                                items(state.annotations, key = { it.id }) { annotation ->
                                    OutlinedCard(Modifier.fillMaxWidth().testTag("annotation-${annotation.id}")) {
                                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                                            Text(annotation.anchor.quote, style = MaterialTheme.typography.titleSmall)
                                            if (annotation.note.isNotEmpty()) Text(annotation.note)
                                            Text("第 ${annotation.anchor.blockIndex + 1} 段 · ${dateLabel(annotation.updatedAt)}", style = MaterialTheme.typography.labelSmall)
                                            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                                TextButton(onClick = { model.locate(annotation) }, enabled = !state.busy, modifier = Modifier.testTag("annotation-locate-${annotation.id}")) { Text("定位原文") }
                                                TextButton(onClick = { model.edit(annotation) }, enabled = !state.busy, modifier = Modifier.testTag("annotation-edit-${annotation.id}")) { Text("编辑") }
                                                TextButton(onClick = { model.requestDelete(annotation) }, enabled = !state.busy, modifier = Modifier.testTag("annotation-delete-${annotation.id}")) { Text("删除") }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if (state.confirmDiscard) AlertDialog(onDismissRequest = model::keepEditing, title = { Text("放弃未保存的批注？") },
        text = { Text("尚未保存的修改将被丢弃。") },
        confirmButton = { TextButton(onClick = model::discard, modifier = Modifier.testTag("annotation-discard")) { Text("放弃修改") } },
        dismissButton = { TextButton(onClick = model::keepEditing) { Text("继续编辑") } })
    state.deleting?.let {
        AlertDialog(onDismissRequest = model::cancelDelete, title = { Text("删除这条批注？") },
            text = { Column { Text(it.anchor.quote); state.error?.let { error -> Text(error, color = MaterialTheme.colorScheme.error) } } },
            confirmButton = { TextButton(onClick = { model.delete() }, enabled = !state.busy, modifier = Modifier.testTag("annotation-confirm-delete")) { Text("确认删除") } },
            dismissButton = { TextButton(onClick = model::cancelDelete, enabled = !state.busy) { Text("保留批注") } })
    }
}
