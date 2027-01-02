package org.ielts.evo.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import org.ielts.evo.android.data.DictionaryResourceState
import org.ielts.evo.android.domain.*

val LocalVocabulary = staticCompositionLocalOf<VocabularyViewModel?> { null }

@Composable
fun VocabularyScreen(model: VocabularyViewModel, dictation: DictationViewModel? = null) {
    val state by model.state.collectAsStateWithLifecycle()
    val dictationState = dictation?.state?.collectAsStateWithLifecycle()?.value
    val dictationTab = dictationState?.tab == true
    val timingError = state.timingError
    var licenses by remember { mutableStateOf(false) }
    if (dictationTab && dictationState?.screen == DictationScreen.PRACTICE) {
        Box(Modifier.fillMaxSize().padding(horizontal = 20.dp)) { DictationScreenContent(requireNotNull(dictation)) }
        return
    }
    Column(Modifier.fillMaxSize().padding(horizontal = 20.dp).testTag("vocabulary-screen")) {
        Text("词汇", style = MaterialTheme.typography.headlineMedium, modifier = Modifier.padding(vertical = 16.dp).semantics { heading() })
        @OptIn(ExperimentalLayoutApi::class)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            FilterChip(!state.savedTab && !dictationTab, { if (dictation != null) dictation.tab(false) { model.tab(false) } else model.tab(false) }, label = { Text("查词") }, modifier = Modifier.testTag("vocabulary-lookup-tab"))
            FilterChip(state.savedTab && !dictationTab, { if (dictation != null) dictation.tab(false) { model.tab(true) } else model.tab(true) }, label = { Text("词汇本（${state.entries.size}）") }, modifier = Modifier.testTag("vocabulary-saved-tab"))
            if (dictation != null) FilterChip(dictationTab, { if (!dictationTab) dictation.tab(true) }, label = { Text("听写") }, modifier = Modifier.testTag("vocabulary-dictation-tab"))
        }
        if (timingError != null) { Text(timingError, color = MaterialTheme.colorScheme.error, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }); TextButton(onClick = model::retryTiming) { Text("重试保存浏览时长") } }
        if (dictationTab) DictationScreenContent(requireNotNull(dictation))
        else if (state.savedTab) {
            OutlinedTextField(state.filter, model::filter, label = { Text("搜索词面、释义或笔记") }, singleLine = true,
                modifier = Modifier.fillMaxWidth().testTag("vocabulary-filter"))
            LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("vocabulary-list"), contentPadding = PaddingValues(vertical = 16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp)) {
                item {
                    if (state.listError != null) { Text(state.listError!!, Modifier.semantics { liveRegion = LiveRegionMode.Polite }); TextButton(onClick = model::reload) { Text("重新读取词汇本") } }
                    else if (!state.loaded) Text("正在读取词汇本…")
                    else if (state.entries.isEmpty()) Text("暂无收藏。在正文长按选词，或通过查词添加词汇。")
                    state.notice?.let { Text(it, Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
                }
                val query = VocabularyText.word(state.filter)
                val rows = state.entries.filter { query in VocabularyText.word("${it.word}\n${it.meaning}\n${it.note}") }
                if (rows.isEmpty() && state.entries.isNotEmpty()) item { Text("没有匹配的收藏") }
                items(rows, key = { it.id }) { entry ->
                    OutlinedCard(onClick = { model.detail(entry) }, enabled = !state.busy && !state.operation,
                        modifier = Modifier.fillMaxWidth().testTag("vocabulary-entry-${entry.id}")) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            Text(entry.word, style = MaterialTheme.typography.titleMedium)
                            Text(entry.meaning)
                            Text("${dateLabel(entry.createdAt)} · ${entry.contexts.size} 段语境", style = MaterialTheme.typography.labelSmall)
                        }
                    }
                }
            }
        } else Column(Modifier.weight(1f).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            Text("无需联网即可查词。可选择词典释义，或为未收录的词填写自定义释义。")
            Button(onClick = { model.lookup() }, enabled = !state.busy && !state.operation, modifier = Modifier.testTag("vocabulary-search-open")) { Text("查词与收藏") }
            Text("内置 ECDICT 基础词库 · 770,611 条。实际收录和释义来自固定版本，部分条目无中文或音标。词形候选来自词库记录。",
                style = MaterialTheme.typography.bodyMedium)
            TextButton(onClick = { licenses = true }, modifier = Modifier.testTag("dictionary-license")) { Text("词典来源与许可") }
        }
    }
    if (licenses) {
        val context = LocalContext.current
        val notice = remember { context.assets.open("licenses/THIRD_PARTY_NOTICES.md").bufferedReader().use { it.readText() } +
            "\n\n" + context.assets.open("licenses/ECDICT-MIT.txt").bufferedReader().use { it.readText() } }
        AlertDialog(onDismissRequest = { licenses = false }, title = { Text("词典来源与许可") },
            text = { Text(notice, Modifier.verticalScroll(rememberScrollState())) },
            confirmButton = { TextButton(onClick = { licenses = false }) { Text("关闭") } })
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun VocabularyDialogs(model: VocabularyViewModel) {
    val state by model.state.collectAsStateWithLifecycle()
    val enabled = !state.busy && !state.operation
    if (state.lookupOpen || state.editor != null || state.detail != null) Dialog(onDismissRequest = model::close,
        properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false, dismissOnClickOutside = false)) {
        val view = LocalView.current
        DisposableEffect(view) {
            val listener = android.view.ViewTreeObserver.OnWindowFocusChangeListener(model::focused)
            view.viewTreeObserver.addOnWindowFocusChangeListener(listener)
            model.focused(view.hasWindowFocus())
            onDispose { view.viewTreeObserver.removeOnWindowFocusChangeListener(listener); model.focused(false) }
        }
        BoxWithConstraints(Modifier.fillMaxSize().background(Color.Black.copy(alpha = .32f)).safeDrawingPadding().imePadding(), contentAlignment = Alignment.Center) {
            val short = maxHeight < 300.dp
            Surface(Modifier.widthIn(max = 720.dp).fillMaxWidth().fillMaxHeight(), shape = RoundedCornerShape(16.dp)) {
                Column(Modifier.fillMaxSize().padding(horizontal = 16.dp, vertical = if (short) 4.dp else 16.dp).testTag("vocabulary-dialog").semantics {
                    paneTitle = if (state.editor != null) "收藏词汇" else if (state.detail != null) "词汇详情" else "离线查词"
                }) {
                    FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                        if (!short) Text(if (state.editor != null) "收藏词汇" else if (state.detail != null) "词汇详情" else "离线查词",
                            style = MaterialTheme.typography.titleLarge, modifier = Modifier.padding(vertical = 12.dp).semantics { heading() })
                        if (state.editor != null) Button(onClick = model::save, enabled = enabled, modifier = Modifier.testTag("vocabulary-save")) { Text("保存词汇") }
                        TextButton(onClick = model::close, enabled = !state.busy, modifier = Modifier.testTag("vocabulary-close")) { Text("关闭") }
                    }
                    if (state.busy || state.searching) LinearProgressIndicator(Modifier.fillMaxWidth())
                    Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                        val editor = state.editor
                        val detail = state.detail
                        if (editor != null) {
                            OutlinedTextField(editor.word, model::word, enabled = enabled && editor.dictionary == null, label = { Text("词面") },
                                modifier = Modifier.fillMaxWidth().testTag("vocabulary-word"))
                            OutlinedTextField(editor.meaning, model::meaning, enabled = enabled, label = { Text("收藏释义") }, minLines = 2,
                                modifier = Modifier.fillMaxWidth().testTag("vocabulary-meaning"))
                            OutlinedTextField(editor.note, model::note, enabled = enabled, label = { Text("笔记（选填）") }, minLines = 2,
                                modifier = Modifier.fillMaxWidth().testTag("vocabulary-note"))
                            editor.context?.let { VocabularyContext(it) }
                            Text("同词同释义会补充语境，并保留已有笔记；不同释义独立收藏。", style = MaterialTheme.typography.bodySmall)
                        } else if (detail != null) {
                            VocabularyDetail(detail)
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Button(onClick = model::edit, enabled = enabled, modifier = Modifier.testTag("vocabulary-edit")) { Text("编辑词汇") }
                                TextButton(onClick = model::requestDelete, enabled = enabled, modifier = Modifier.testTag("vocabulary-delete")) { Text("删除词汇") }
                            }
                        } else {
                            OutlinedTextField(state.query, model::query, enabled = enabled, label = { Text("输入单词或词组") }, singleLine = true,
                                modifier = Modifier.fillMaxWidth().testTag("dictionary-query"))
                            if (state.resource == DictionaryResourceState.LOADING) Text("正在准备离线词典，首次使用可能需要片刻…")
                            val result = state.result
                            if (result != null && !state.searching) {
                                if (!result.available) {
                                    Text("离线词典暂时不可用。已收藏的词汇仍可阅读和编辑。", modifier = Modifier.testTag("dictionary-unavailable"))
                                    TextButton(onClick = model::retryDictionary, enabled = enabled) { Text("重新准备词典") }
                                } else if (result.exact == null && state.query.isNotBlank()) Text("未收录", modifier = Modifier.testTag("dictionary-missing").semantics { liveRegion = LiveRegionMode.Polite })
                                result.exact?.let { entry ->
                                    Text(entry.word, style = MaterialTheme.typography.headlineSmall, modifier = Modifier.testTag("dictionary-headword"))
                                    if (entry.phonetic.isNotBlank()) Text(entry.phonetic)
                                    entry.senses().forEachIndexed { index, sense ->
                                        OutlinedCard(onClick = { model.collect(entry, sense.text) }, enabled = enabled,
                                            modifier = Modifier.fillMaxWidth().testTag("dictionary-sense-$index")) {
                                            Column(Modifier.padding(12.dp)) { Text(if (sense.language == "zh") "中文释义" else "English definition", style = MaterialTheme.typography.labelSmall); Text(sense.text) }
                                        }
                                    }
                                    if (entry.senses().isEmpty()) Text("此条目没有释义，可填写自定义项。")
                                }
                                if (result.candidates.isNotEmpty()) Text("词形候选（来自词库 exchange）", style = MaterialTheme.typography.titleSmall)
                                result.candidates.forEach { entry -> TextButton(onClick = { model.query(entry.word) }, enabled = enabled,
                                    modifier = Modifier.testTag("dictionary-candidate-${entry.key}")) { Text(entry.word) } }
                                if (result.suggestions.isNotEmpty()) Text("前缀建议（最多 20 条）", style = MaterialTheme.typography.titleSmall)
                                result.suggestions.forEach { entry -> TextButton(onClick = { model.query(entry.word) }, enabled = enabled,
                                    modifier = Modifier.testTag("dictionary-suggestion-${entry.key}")) { Text(entry.word) } }
                                if (result.exact == null || result.exact.senses().isEmpty()) Button(onClick = { model.collect(null) },
                                    enabled = enabled && state.query.isNotBlank(), modifier = Modifier.testTag("vocabulary-custom")) { Text("填写自定义释义") }
                            }
                        }
                        state.timingError?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }); TextButton(onClick = model::retryTiming) { Text("重试保存浏览时长") } }
                        state.error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("vocabulary-error").semantics { liveRegion = LiveRegionMode.Polite }) }
                        state.duplicate?.let { TextButton(onClick = { model.showDuplicate(true) }, modifier = Modifier.testTag("vocabulary-open-duplicate")) { Text("查看已有记录") } }
                        state.notice?.let { Text(it, modifier = Modifier.testTag("vocabulary-notice").semantics { liveRegion = LiveRegionMode.Polite }) }
                        Spacer(Modifier.height(16.dp))
                    }
                }
            }
        }
    }
    if (state.discard) AlertDialog(onDismissRequest = model::keepEditing, title = { Text("放弃未保存的词汇修改？") },
        confirmButton = { TextButton(onClick = model::discard, modifier = Modifier.testTag("vocabulary-discard")) { Text("放弃修改") } },
        dismissButton = { TextButton(onClick = model::keepEditing) { Text("继续编辑") } })
    state.deleting?.let { entry -> AlertDialog(onDismissRequest = model::cancelDelete, title = { Text("删除这条词汇？") },
        text = { Column { Text("${entry.word}\n${entry.meaning}\n此条词汇、语境及其关联的详情浏览计时将被删除。独立查词计时会保留。"); state.error?.let { Text(it) } } },
        confirmButton = { TextButton(onClick = model::delete, enabled = enabled, modifier = Modifier.testTag("vocabulary-confirm-delete")) { Text("确认删除") } },
        dismissButton = { TextButton(onClick = model::cancelDelete, enabled = enabled, modifier = Modifier.testTag("vocabulary-cancel-delete")) { Text("保留词汇") } }) }
    if (state.showDuplicate) state.duplicate?.let { entry -> AlertDialog(onDismissRequest = { model.showDuplicate(false) },
        title = { Text("已有记录") }, text = { Column(Modifier.verticalScroll(rememberScrollState())) { VocabularyDetail(entry) } },
        confirmButton = { TextButton(onClick = { model.showDuplicate(false) }) { Text("返回当前输入") } }) }
}

@Composable
private fun VocabularyDetail(entry: VocabularyEntry) {
    Text(entry.word, style = MaterialTheme.typography.headlineSmall, modifier = Modifier.testTag("vocabulary-detail-word"))
    Text(entry.meaning, modifier = Modifier.testTag("vocabulary-detail-meaning"))
    if (entry.note.isNotEmpty()) Text(entry.note, modifier = Modifier.testTag("vocabulary-detail-note"))
    Text("首次收藏 ${dateLabel(entry.createdAt)}", style = MaterialTheme.typography.labelSmall)
    Text(if (entry.dictionary == null) "自定义词汇" else "ECDICT · ${entry.dictionary.sourceCommit.take(12)}", style = MaterialTheme.typography.labelSmall)
    if (entry.contexts.isEmpty()) Text("未附加阅读语境")
    entry.contexts.forEach { VocabularyContext(it) }
}

@Composable
private fun VocabularyContext(context: VocabularyContextSnapshot) {
    OutlinedCard(Modifier.fillMaxWidth().testTag("vocabulary-context")) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(context.title, style = MaterialTheme.typography.titleSmall)
            Text("原选词：${context.quote}", style = MaterialTheme.typography.labelLarge)
            val highlight = MaterialTheme.colorScheme.secondaryContainer
            Text(buildAnnotatedString { append(context.text); addStyle(SpanStyle(background = highlight, fontWeight = FontWeight.Bold), context.start, context.end) })
            Text("收藏时的第 ${context.blockIndex + 1} 段 · 内容版本 ${context.versionId.take(12)}", style = MaterialTheme.typography.labelSmall)
        }
    }
}
