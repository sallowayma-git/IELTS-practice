package org.ielts.evo.android.ui

import android.content.Intent
import android.provider.Settings
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import org.ielts.evo.android.domain.*

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun DictationScreenContent(model: DictationViewModel) {
    val state by model.state.collectAsStateWithLifecycle()
    val enabled = !state.busy && !state.operation
    var voiceSettings by rememberSaveable { mutableStateOf(false) }
    Column(Modifier.fillMaxSize().testTag("dictation-screen")) {
        if (state.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
        LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("dictation-list"), verticalArrangement = Arrangement.spacedBy(12.dp),
            contentPadding = PaddingValues(vertical = 12.dp)) {
            item {
                if (state.screen != DictationScreen.HOME) TextButton(onClick = { model.back() }, enabled = enabled,
                    modifier = Modifier.testTag("dictation-back")) { Text("保存并返回听写") }
                state.error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("dictation-error").semantics { liveRegion = LiveRegionMode.Polite }) }
                state.notice?.let { Text(it, modifier = Modifier.testTag("dictation-notice").semantics { liveRegion = LiveRegionMode.Polite }) }
            }
            when (state.screen) {
                DictationScreen.HOME -> {
                    item {
                        Text("离线听写", style = MaterialTheme.typography.titleLarge, modifier = Modifier.semantics { heading() })
                        Text("用已安装的英语离线语音练习收藏词汇。每词提交后查看反馈，未完成的轮次会分别保存。")
                        Button(onClick = { model.newRound() }, enabled = enabled, modifier = Modifier.testTag("dictation-new")) { Text("新建练习") }
                        Text("未完成轮次（${state.drafts.size}）", style = MaterialTheme.typography.titleMedium)
                        if (state.drafts.isEmpty()) Text("暂无未完成练习")
                    }
                    items(state.drafts, key = { "draft-${it.id}" }) { draft ->
                        OutlinedCard(Modifier.fillMaxWidth().testTag("dictation-draft-${draft.id}")) {
                            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                                Text("已提交 ${draft.progress.count { it.answer != null }} / ${draft.items.size} 词")
                                Text("最近保存 ${dateLabel(draft.updatedAt)}")
                                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    Button(onClick = { model.open(draft.id) }, enabled = enabled) { Text("继续练习") }
                                    TextButton(onClick = { model.requestDelete(DictationDeletion(draft = draft)) }, enabled = enabled) { Text("删除本轮") }
                                }
                            }
                        }
                    }
                    item { Text("完成记录（${state.attempts.size}）", style = MaterialTheme.typography.titleMedium) }
                    items(state.attempts, key = { "attempt-${it.id}" }) { attempt ->
                        OutlinedCard(Modifier.fillMaxWidth().testTag("dictation-attempt-${attempt.id}")) {
                            Column(Modifier.padding(16.dp)) {
                                Text("${attempt.correct} / ${attempt.total} 正确 · ${dateLabel(attempt.submittedAt)}")
                                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    TextButton(onClick = { model.showResult(attempt) }, enabled = enabled) { Text("回顾结果") }
                                    TextButton(onClick = { model.requestDelete(DictationDeletion(attempt = attempt)) }, enabled = enabled) { Text("删除记录") }
                                }
                            }
                        }
                    }
                }
                DictationScreen.CREATE -> {
                    item {
                        Text("新建听写", style = MaterialTheme.typography.titleLarge, modifier = Modifier.semantics { heading() })
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            listOf(null to "手动选词", 10 to "随机 10 词", 20 to "随机 20 词").forEach { (count, text) ->
                                FilterChip(state.count == count, { model.mode(count) }, enabled = enabled, label = { Text(text) },
                                    modifier = Modifier.testTag("dictation-mode-${count ?: "manual"}"))
                            }
                        }
                        Text("相同词面的不同释义合为一题；开始后保留所选释义和语境快照。词序随机生成，续练保持不变。")
                        VoiceSummary(state.voice)
                        TextButton(onClick = { voiceSettings = true }, enabled = enabled, modifier = Modifier.testTag("dictation-voices")) { Text("选择离线语音") }
                        val count = if (state.count == null) state.selected.values.map { DictationComparison.normalize(it.word) }.distinct().size
                            else minOf(state.count!!, state.entries.map { DictationComparison.normalize(it.word) }.distinct().size)
                        Text("本轮 $count 个不同词面")
                        Button(onClick = { model.start() }, enabled = enabled && state.voice != null && count > 0,
                            modifier = Modifier.testTag("dictation-start")) { Text("开始听写") }
                        if (state.entries.isEmpty()) Text("请先在词汇本收藏词汇。")
                        if (state.count == null) {
                            OutlinedTextField(state.query, model::query, singleLine = true, enabled = enabled, label = { Text("搜索收藏词汇") },
                                modifier = Modifier.fillMaxWidth().testTag("dictation-filter"))
                            FlowRow {
                                TextButton(onClick = model::selectFiltered, enabled = enabled) { Text("全选当前筛选结果") }
                                TextButton(onClick = model::clearSelection, enabled = enabled) { Text("清空选择") }
                            }
                        } else Text("从全部收藏随机抽取；不足时使用全部不同词面。")
                    }
                    if (state.count == null) items(state.filtered, key = { it.id }) { entry ->
                        Row(Modifier.fillMaxWidth().toggleable(entry.id in state.selected, enabled = enabled, role = Role.Checkbox) { model.toggle(entry) }
                            .padding(vertical = 8.dp).testTag("dictation-select-${entry.id}")) {
                            Checkbox(entry.id in state.selected, onCheckedChange = null, enabled = enabled)
                            Column(Modifier.weight(1f).padding(start = 8.dp)) { Text(entry.word); Text(entry.meaning) }
                        }
                    }
                }
                DictationScreen.PRACTICE -> state.draft?.let { draft ->
                    item {
                        Text("第 ${draft.index + 1} / ${draft.items.size} 词", style = MaterialTheme.typography.titleLarge,
                            modifier = Modifier.testTag("dictation-progress").semantics { heading() })
                        Text("练习用时 ${state.elapsedMs / 1000} 秒", modifier = Modifier.testTag("dictation-elapsed"))
                        if (state.saveError != null) {
                            Text(state.saveError!!, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("dictation-save-error").semantics { liveRegion = LiveRegionMode.Polite })
                            TextButton(onClick = model::retrySave, enabled = enabled) { Text("重试保存") }
                        } else Text(if (state.savedRevision >= draft.revision) "已保存" else "正在保存…", modifier = Modifier.testTag("dictation-save-state"))
                        if (draft.feedback) {
                            Text("本词反馈已保存", modifier = Modifier.testTag("dictation-feedback"))
                            DictationFeedback(draft.items[draft.index], draft.current, announce = true)
                            Button(onClick = { model.next() }, enabled = enabled, modifier = Modifier.testTag("dictation-next")) { Text("下一词") }
                        } else {
                            if (draft.paused) Text("练习已暂停")
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Button(onClick = { model.play() }, enabled = enabled && !draft.paused, modifier = Modifier.testTag("dictation-play")) {
                                    Text(if (state.pending != null) "重新播放" else if (draft.current.plays > 0) "重播" else "播放")
                                }
                                TextButton(onClick = model::pause, enabled = enabled, modifier = Modifier.testTag("dictation-pause")) { Text(if (draft.paused) "继续计时" else "暂停") }
                                TextButton(onClick = { voiceSettings = true }, enabled = enabled, modifier = Modifier.testTag("dictation-voices")) { Text("语音设置") }
                            }
                            // Keep speech progress readable without speaking over the dictated word.
                            if (state.pending != null) Text("正在播放…", modifier = Modifier.testTag("dictation-playing"))
                            else Text(if (draft.current.plays > 0) "已完整播放 ${draft.current.plays} 次" else "请先完整播放一次，再提交答案。", modifier = Modifier.testTag("dictation-playback-status"))
                            OutlinedTextField(draft.current.input, model::input, enabled = enabled && !draft.paused,
                                label = { Text("输入听到的词") }, modifier = Modifier.fillMaxWidth().testTag("dictation-input"),
                                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false, keyboardType = KeyboardType.Ascii))
                            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Button(onClick = { model.submit(false) }, enabled = enabled && !draft.paused && draft.current.plays > 0,
                                    modifier = Modifier.testTag("dictation-submit")) { Text("提交本词") }
                                TextButton(onClick = { model.submit(true) }, enabled = enabled && !draft.paused && draft.current.plays > 0,
                                    modifier = Modifier.testTag("dictation-unknown")) { Text("不知道") }
                            }
                        }
                    }
                }
                DictationScreen.RESULT -> state.result?.let { result ->
                    item {
                        Text("本轮完成", style = MaterialTheme.typography.titleLarge, modifier = Modifier.testTag("dictation-result").semantics { heading() })
                        Text("${result.correct} / ${result.total} 正确", modifier = Modifier.testTag("dictation-score").semantics { liveRegion = LiveRegionMode.Polite })
                        Text("练习用时 ${result.draft.durationMs / 1000} 秒 · ${dateLabel(result.submittedAt)}")
                        Text("比较规则 v${result.draft.policyVersion}：忽略大小写及首尾、连续空白；保留标点、连字符和词形差异。")
                    }
                    items(result.draft.items.indices.toList(), key = { it }) { index ->
                        OutlinedCard(Modifier.fillMaxWidth()) {
                            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                                Text("第 ${index + 1} 词")
                                DictationFeedback(result.draft.items[index], result.draft.progress[index])
                            }
                        }
                    }
                }
            }
            item { Spacer(Modifier.height(24.dp)) }
        }
    }
    if (voiceSettings) DictationVoiceDialog(state, model) { voiceSettings = false }
    state.deleting?.let { AlertDialog(onDismissRequest = model::cancelDelete, title = { Text("删除这一轮听写？") },
        text = { Text("本轮进度或结果将被删除，其他轮次与词汇收藏保持不变。") },
        confirmButton = { TextButton(onClick = { model.delete() }, enabled = enabled, modifier = Modifier.testTag("dictation-confirm-delete")) { Text("确认删除") } },
        dismissButton = { TextButton(onClick = model::cancelDelete, enabled = enabled) { Text("保留") } }) }
}

@Composable private fun VoiceSummary(voice: DictationVoice?) {
    Text(voice?.let { "${it.engineLabel} · ${it.locale} · ${it.name}" } ?: "没有选定的英语离线语音")
}
@Composable private fun DictationVoiceDialog(state: DictationUiState, model: DictationViewModel, dismiss: () -> Unit) {
    val context = LocalContext.current
    var settingsError by remember { mutableStateOf(false) }
    val enabled = !state.busy && !state.operation
    AlertDialog(onDismissRequest = { if (enabled) dismiss() }, title = { Text("系统英语离线语音") }, text = {
        LazyColumn(Modifier.testTag("dictation-voice-list").selectableGroup(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
          item { Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("仅使用已安装且不需要联网的英语资源，语速与音高均为 1.0。")
            VoiceSummary(state.voice)
            TextButton(onClick = { model.detect() }, enabled = enabled, modifier = Modifier.testTag("dictation-detect")) { Text("重新检测") }
            TextButton(onClick = {
                settingsError = runCatching { context.startActivity(Intent("com.android.settings.TTS_SETTINGS")) }.isFailure &&
                    runCatching { context.startActivity(Intent(Settings.ACTION_SETTINGS)) }.isFailure
            }, enabled = enabled, modifier = Modifier.testTag("dictation-system-settings")) { Text("打开系统语音设置") }
            if (settingsError) Text("无法打开设置，请从设备设置中打开文字转语音。", Modifier.semantics { liveRegion = LiveRegionMode.Polite })
            if (state.catalog?.voices.isNullOrEmpty()) Text("未检测到可用语音。请在系统设置中准备英语离线资源，然后返回重新检测。")
            if (state.catalog?.unavailableEngines?.let { it > 0 } == true) Text("部分引擎初始化失败，可在系统设置中检查后重试。")
            state.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
          } }
            items(state.catalog?.voices.orEmpty(), key = { "${it.engine}:${it.name}:${it.locale}" }) { voice ->
                Row(Modifier.fillMaxWidth().selectable(state.voice == voice, enabled = enabled, role = Role.RadioButton,
                    onClick = { model.voice(voice) }).padding(vertical = 8.dp).testTag("dictation-voice-${voice.name}")) {
                    RadioButton(selected = state.voice == voice, onClick = null, enabled = enabled)
                    Text("${voice.engineLabel}\n${voice.locale} · ${voice.name}", Modifier.weight(1f).padding(start = 8.dp))
                }
            }
        }
    }, confirmButton = { TextButton(onClick = dismiss, enabled = enabled, modifier = Modifier.testTag("dictation-voice-close")) { Text("返回练习") } })
}

/** Only composed after a committed answer, never hidden behind accessibility semantics. */
@Composable private fun DictationFeedback(item: DictationItem, progress: DictationProgress, announce: Boolean = false) {
    val answer = requireNotNull(progress.answer)
    Text(if (answer.correct) "正确" else "错误", modifier = Modifier.testTag("dictation-correctness").semantics {
        if (announce) liveRegion = LiveRegionMode.Polite
    })
    Text("原答案：${item.word}", style = MaterialTheme.typography.titleMedium, modifier = Modifier.testTag("dictation-original"))
    Text("你的输入：${answer.input.ifEmpty { "（空）" }}${if (answer.unknown) "（不知道）" else ""}")
    item.entries.forEach { entry ->
        Text(entry.meaning)
        if (entry.note.isNotEmpty()) Text(entry.note)
        Text(entry.dictionary?.let { "ECDICT · ${it.sourceCommit.take(12)}" } ?: "自定义词汇", style = MaterialTheme.typography.labelSmall)
        entry.contexts.forEach { context ->
            Text(context.title, style = MaterialTheme.typography.titleSmall)
            Text(context.text)
            Text("收藏时的第 ${context.blockIndex + 1} 段 · 内容版本 ${context.versionId.take(12)}", style = MaterialTheme.typography.labelSmall)
        }
    }
    progress.voice?.let { Text("发音：${it.engineLabel} ${it.engineVersion} · ${it.locale} · ${it.name}", style = MaterialTheme.typography.labelSmall) }
}
