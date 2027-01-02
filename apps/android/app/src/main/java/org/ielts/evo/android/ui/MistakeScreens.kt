package org.ielts.evo.android.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import org.ielts.evo.android.domain.*

@Composable
fun MistakeScreenContent(state: MistakeUiState, model: MistakeReviewViewModel, annotations: AnnotationViewModel) {
    when (state.screen) {
        MistakeScreen.LIST -> MistakeList(state, model)
        else -> state.detail?.let { MistakeContent(state, model, annotations) }
    }
    if (state.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
    if (state.deleting) AlertDialog(onDismissRequest = model::cancelDelete, title = { Text("删除这条错题？") },
        text = { Text("将删除这道题或题组、未完成重练和全部重练结果。原阅读历史、其他草稿和批注保留。此操作无法撤销。") },
        confirmButton = { TextButton(onClick = { model.delete() }, enabled = !state.busy, modifier = Modifier.testTag("mistake-delete-confirm")) { Text("确认删除") } },
        dismissButton = { TextButton(onClick = model::cancelDelete, enabled = !state.busy) { Text("取消") } })
    if (state.confirming) AlertDialog(onDismissRequest = model::cancelSubmit, title = { Text("提交本次重练？") },
        text = { Text("未填写的题目按未答记录。本次结果将单独保存，原阅读成绩保持不变。") },
        confirmButton = { TextButton(onClick = { model.submit() }, enabled = !state.busy, modifier = Modifier.testTag("mistake-submit-confirm")) { Text("确认提交") } },
        dismissButton = { TextButton(onClick = model::cancelSubmit, enabled = !state.busy) { Text("继续检查") } })
    state.error?.let { AlertDialog(onDismissRequest = model::dismissError, title = { Text("暂时无法完成") }, text = { Text(it) },
        confirmButton = { TextButton(onClick = model::dismissError) { Text("知道了") } }) }
}

@Composable
@OptIn(ExperimentalLayoutApi::class)
private fun MistakeList(state: MistakeUiState, model: MistakeReviewViewModel) {
    val rows = state.items.filter { when (state.filter) { "pending" -> it.latest?.allCorrect != true; "correct" -> it.latest?.allCorrect == true; else -> true } }
    LazyColumn(Modifier.fillMaxSize().testTag("mistake-list"), contentPadding = PaddingValues(20.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
        item { Text("错题复习", style = MaterialTheme.typography.headlineMedium, modifier = Modifier.semantics { heading() }) }
        item { Text("按原作答分别保存。删除阅读历史后，仍可在这里继续复习。") }
        item { FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf("pending" to "待复习", "correct" to "已答对", "all" to "全部").forEach { (key, title) ->
                FilterChip(selected = state.filter == key, onClick = { model.filter(key) }, label = { Text(title) }, modifier = Modifier.testTag("mistake-filter-$key"))
            }
        } }
        if (rows.isEmpty()) item { Text(if (state.items.isEmpty()) "暂无错题。提交阅读练习后，错误和未答题会自动收集到这里。" else "这个分类中暂无错题。", Modifier.testTag("mistake-empty")) }
        items(rows, key = { it.entry.id }) { row ->
            val group = row.entry.group(row.source)
            val original = row.entry.original(row.source)
            val wrong = original.score.comparisons.filter { it.questionId in row.entry.wrongQuestionIds }
            val unanswered = wrong.count { it.userAnswer.none(String::isNotBlank) }
            OutlinedCard(onClick = { model.open(row.entry.id) }, enabled = !state.busy, modifier = Modifier.fillMaxWidth().testTag("mistake-item")) {
                Column(Modifier.padding(18.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(row.source.title, style = MaterialTheme.typography.titleMedium)
                    Text("${original.asset.title} · Q${group.questions.joinToString("、") { it.displayNumber }}")
                    Text("${dateLabel(row.source.submittedAt)} · 原答错误 ${wrong.size - unanswered} 题 · 未答 $unanswered 题")
                    Text("重练 ${row.reviewCount} 次 · ${if (row.latest?.allCorrect == true) "已答对" else "待复习"}${if (row.hasDraft) " · 有未完成重练" else ""}")
                    row.latest?.let { Text("最近结果：${scoreLabel(it.score.correct)} / ${scoreLabel(it.score.total)}") }
                }
            }
        }
    }
}

@Composable
@OptIn(ExperimentalLayoutApi::class)
private fun MistakeContent(state: MistakeUiState, model: MistakeReviewViewModel, annotations: AnnotationViewModel) {
    val detail = requireNotNull(state.detail)
    val original = detail.entry.original(detail.source)
    val group = detail.entry.group(detail.source)
    val retry = state.screen == MistakeScreen.RETRY
    val draft = state.draft?.practice
    val passage = remember(detail.entry.id, state.draft?.id, state.screen) { LazyListState(draft?.passageIndex ?: 0, draft?.passageOffset ?: 0) }
    val questions = remember(detail.entry.id, state.draft?.id, state.screen) { LazyListState(draft?.questionIndex ?: 0, draft?.questionOffset ?: 0) }
    var readPane by remember(detail.entry.id, state.screen) { mutableStateOf("questions") }
    if (retry) {
        PersistMistakeScroll("passage", passage, model)
        PersistMistakeScroll("questions", questions, model)
    }
    BoxWithConstraints(Modifier.fillMaxSize().testTag("mistake-window")) {
        val controlsMax = maxHeight * .4f
        val density = LocalDensity.current
        var controlsHeight by remember { mutableStateOf(0.dp) }
        val layoutHeight = if (WindowInsets.isImeVisible) maxHeight - minOf(controlsHeight, controlsMax) else maxHeight
        val dual = maxWidth >= 840.dp && layoutHeight >= 480.dp
        Column(Modifier.fillMaxSize()) {
            Column(Modifier.fillMaxWidth().heightIn(max = controlsMax).verticalScroll(rememberScrollState())
                .onSizeChanged { controlsHeight = with(density) { it.height.toDp() } }.padding(horizontal = 16.dp, vertical = 8.dp)) {
                TextButton(onClick = { model.back {} }, enabled = !state.busy, modifier = Modifier.testTag("mistake-back")) { Text("‹ ${if (state.screen == MistakeScreen.DETAIL) "错题列表" else "错题详情"}") }
                Text(original.asset.title, style = MaterialTheme.typography.titleMedium, modifier = Modifier.semantics { heading() })
                if (!detail.sourceAvailable) Text("原阅读历史已删除，独立错题快照仍保留。", Modifier.testTag("mistake-source-deleted"))
                if (retry) {
                    // A live region containing the clock interrupts screen-reader navigation every second.
                    Text("重练用时 ${durationLabel(state.elapsedMs)}", Modifier.testTag("mistake-elapsed"))
                    Text(if (state.saveError != null) "保存失败" else if (state.savedRevision >= (draft?.revision ?: 0)) "已保存" else "保存中…",
                        Modifier.testTag("mistake-save-state"))
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        OutlinedButton(onClick = model::pause, enabled = !state.busy, modifier = Modifier.testTag("mistake-pause")) { Text(if (draft?.manuallyPaused == true) "继续计时" else "暂停计时") }
                        Button(onClick = model::requestSubmit, enabled = !state.busy, modifier = Modifier.testTag("mistake-submit")) { Text("提交重练") }
                    }
                    state.saveError?.let {
                        Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("mistake-save-error").semantics { liveRegion = LiveRegionMode.Polite })
                        TextButton(onClick = model::retrySave, enabled = !state.busy) { Text("重试保存") }
                    }
                } else {
                    Button(onClick = { model.beginRetry() }, enabled = !state.busy, modifier = Modifier.testTag("mistake-retry")) { Text(if (detail.draft != null) "继续重练" else "开始重练") }
                }
                if (!dual) Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    val pane = if (retry) draft?.pane else readPane
                    listOf("passage" to "原文", "questions" to "题目").forEach { (key, title) ->
                        FilterChip(selected = pane == key, onClick = { if (retry) model.pane(key) else readPane = key }, label = { Text(title) }, modifier = Modifier.testTag("mistake-pane-$key"))
                    }
                }
            }
            val questionPane: @Composable (Modifier) -> Unit = { modifier ->
                var viewport by remember { mutableIntStateOf(0) }
                LazyColumn(modifier.fillMaxHeight().onSizeChanged { viewport = it.height }.testTag("mistake-questions"), state = questions,
                    contentPadding = PaddingValues(20.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                    item { Column { group.blocks.forEach { RichBlock(it) } } }
                    if (retry && draft != null) {
                        if (group.sharedSelection) item { SharedChoiceCard(group, draft, state.busy, model) }
                        else items(group.questions, key = { it.id }) { QuestionCard(group, it, draft, state.busy, model, viewport) }
                    } else {
                        state.result?.let { result -> item {
                            Text("第 ${result.sequence} 次重练：${scoreLabel(result.score.correct)} / ${scoreLabel(result.score.total)} · ${if (result.allCorrect) "已答对" else "待复习"}",
                                Modifier.testTag("mistake-result").semantics { liveRegion = LiveRegionMode.Polite }, style = MaterialTheme.typography.titleLarge)
                            Text("${dateLabel(result.submittedAt)} · ${durationLabel(result.draft.practice.durationMs)}")
                        } }
                        items(group.questions, key = { it.id }) { question ->
                            val prior = original.score.comparisons.single { it.questionId == question.id }
                            val comparison = state.result?.score?.comparisons?.single { it.questionId == question.id }
                            OutlinedCard(Modifier.fillMaxWidth()) { Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                                Text("Q${question.displayNumber} · ${if (prior.isCorrect == true) "原答正确（题组上下文）" else if (prior.userAnswer.none(String::isNotBlank)) "原未作答" else "原答错误"}")
                                Text(question.prompt)
                                (if (question.options.isNotEmpty()) question.options else group.options).forEach {
                                    Text("${it.value}. ${it.label}")
                                }
                                Text("原答案：${prior.userAnswer.filter(String::isNotBlank).joinToString("、").ifBlank { "未作答" }}")
                                comparison?.let { Text("本次答案：${it.userAnswer.filter(String::isNotBlank).joinToString("、").ifBlank { "未作答" }}") }
                                Text("参考答案：${prior.correctAnswer.joinToString(" / ")}", Modifier.testTag("mistake-reference-answer"))
                                Text(question.explanation)
                            } }
                        }
                        if (state.screen == MistakeScreen.DETAIL) {
                            item { Text("历次重练（${detail.attempts.size}）", style = MaterialTheme.typography.titleMedium) }
                            items(detail.attempts, key = { it.id }) { attempt ->
                                TextButton(onClick = { model.showResult(attempt) }, modifier = Modifier.fillMaxWidth()) {
                                    Text("第 ${attempt.sequence} 次 · ${scoreLabel(attempt.score.correct)} / ${scoreLabel(attempt.score.total)} · ${dateLabel(attempt.submittedAt)}")
                                }
                            }
                            item { OutlinedButton(onClick = model::requestDelete, enabled = !state.busy, modifier = Modifier.testTag("mistake-delete")) { Text("删除这条错题") } }
                        }
                    }
                }
            }
            // Keep keyed panes under one parent when the IME changes the layout.
            // Moving the focused field between branches would dispose its input session.
            Row(Modifier.weight(1f).fillMaxWidth().then(if (dual) Modifier.testTag("mistake-dual-pane") else Modifier)) {
                val pane = if (retry) draft?.pane else readPane
                if (dual || pane == "passage") key("passage", detail.entry.id) {
                    AnnotatedPassagePane(original.asset, passage, annotations, Modifier.weight(1f).fillMaxHeight())
                }
                if (dual || pane == "questions") key("questions", detail.entry.id) {
                    questionPane(Modifier.weight(1f))
                }
            }
        }
    }
}

@Composable
private fun PersistMistakeScroll(pane: String, list: LazyListState, model: MistakeReviewViewModel) {
    LaunchedEffect(list) {
        snapshotFlow { if (list.isScrollInProgress) null else list.firstVisibleItemIndex to list.firstVisibleItemScrollOffset }
            .filterNotNull().distinctUntilChanged().collect { (index, offset) -> model.scroll(pane, index, offset) }
    }
}
