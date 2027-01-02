package org.ielts.evo.android.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.filterNotNull
import org.ielts.evo.android.domain.*

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PracticeScreen(state: EvoUiState, model: EvoViewModel, annotations: AnnotationViewModel) {
    val focus = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    fun finishInput() { focus.clearFocus(); keyboard?.hide() }
    val session = state.session ?: return
    val asset = session.asset
    val draft = session.draft
    var confirmSubmit by remember(draft.id) { mutableStateOf(false) }
    val passageState = remember(draft.id, asset.id) { LazyListState(draft.passageIndex, draft.passageOffset) }
    val questionsState = remember(draft.id, asset.id) { LazyListState(draft.questionIndex, draft.questionOffset) }
    PersistScroll("passage", passageState, model, asset.id)
    PersistScroll("questions", questionsState, model, asset.id)
    val targetIndices = remember(asset.id) {
        buildMap {
            var index = 0
            asset.groups.forEach { group ->
                index++ // Group instructions precede the answer controls.
                if (group.sharedSelection) {
                    group.questions.forEach { put(it.id, index) }
                    index++
                } else group.questions.forEach { question ->
                    put(question.id, index)
                    index++
                }
            }
        }
    }
    LaunchedEffect(state.jumpSerial) {
        val serial = state.jumpSerial
        if (serial > 0) {
            try { questionsState.animateScrollToItem(targetIndices[draft.currentQuestionId] ?: 0) }
            finally { model.consumeJump(serial) }
        }
    }

    BoxWithConstraints(Modifier.fillMaxSize().testTag("practice-window")) {
        val controlsHeight = maxHeight * .4f
        val density = LocalDensity.current
        var naturalControlsHeight by remember { mutableStateOf(0.dp) }
        val typing = WindowInsets.isImeVisible
        // The 480 dp window breakpoint includes the practice controls. Applying it
        // to the remaining reading area excludes ordinary landscape tablets.
        // With an IME, keep the existing minimum reading viewport so typing can
        // fall back to the focused question pane in a short resized window.
        val layoutHeight = if (typing) maxHeight - minOf(naturalControlsHeight, controlsHeight) else maxHeight
        val dualPane = maxWidth >= 840.dp && layoutHeight >= 480.dp
        Column(Modifier.fillMaxSize()) {
            // Keep a usable reading/input viewport even with landscape IME and 200% text.
            // Every control remains reachable by scrolling this separate controls region.
            Column(Modifier.fillMaxWidth().heightIn(max = controlsHeight).verticalScroll(rememberScrollState()).testTag("practice-controls")) {
                Column(Modifier.onSizeChanged { naturalControlsHeight = with(density) { it.height.toDp() } }) {
                    Surface(color = MaterialTheme.colorScheme.surface) {
                        Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp)) {
                            FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                                TextButton(onClick = { model.navigate(Screen.LIBRARY) }, enabled = !state.busy, modifier = Modifier.testTag("leave-practice")) { Text("‹ 题库") }
                                Text(durationLabel(state.elapsedMs), style = MaterialTheme.typography.titleMedium,
                                    modifier = Modifier.testTag("practice-elapsed").semantics { contentDescription = "练习用时 ${durationLabel(state.elapsedMs)}" })
                                TextButton(onClick = model::togglePause, enabled = !state.busy, modifier = Modifier.testTag("pause")) {
                                    Text(if (draft.manuallyPaused) "继续计时" else "暂停计时")
                                }
                            }
                            state.setSession?.let { set ->
                                Text(set.snapshot.definition.title, style = MaterialTheme.typography.labelLarge)
                                FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    set.snapshot.assets.forEachIndexed { i, passage ->
                                        FilterChip(selected = passage.id == asset.id,
                                            onClick = { finishInput(); model.switchPassage(passage.id) }, enabled = !state.busy,
                                            label = { Text("第 ${i + 1} 篇") }, modifier = Modifier.testTag("set-passage-${i + 1}"))
                                    }
                                }
                            }
                            Text(asset.title, style = MaterialTheme.typography.titleMedium, maxLines = 2, overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.padding(horizontal = 8.dp, vertical = 4.dp))
                            Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.SpaceBetween) {
                                val answered = state.setSession?.draft?.answeredCount ?: draft.answers.values.count { values -> values.any(String::isNotBlank) }
                                Column {
                                    Text("已答 $answered / ${if (state.setSession != null) 40 else asset.questions.size}", style = MaterialTheme.typography.labelMedium)
                                    Text(if (state.saveError != null) "尚未保存" else if (state.savedRevision < draft.revision) "保存中…" else "已保存",
                                        color = if (state.saveError != null) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                                        style = MaterialTheme.typography.labelSmall, modifier = Modifier.testTag("save-status"))
                                }
                                Button(onClick = { finishInput(); confirmSubmit = true }, enabled = !state.busy, modifier = Modifier.testTag("submit-practice")) { Text(if (state.setSession != null) "提交整套" else "提交练习") }
                            }
                            if (state.busy) LinearProgressIndicator(Modifier.fillMaxWidth())
                            state.saveError?.let {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Text(it, Modifier.weight(1f).testTag("practice-save-error").semantics { liveRegion = LiveRegionMode.Polite }, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
                                    TextButton(onClick = model::retrySave, enabled = !state.busy) { Text("重试保存") }
                                }
                            }
                        }
                    }
                    LazyRow(modifier = Modifier.testTag("question-jumps"), contentPadding = PaddingValues(horizontal = 20.dp, vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        val passages = state.setSession?.snapshot?.assets ?: listOf(asset)
                        items(passages.flatMap { p -> p.questions.map { p.id to it } }, key = { "${it.first}:${it.second.id}" }) { (assetId, question) ->
                            val questionDraft = state.setSession?.draft?.passageDraft(assetId) ?: draft
                            val answered = questionDraft.answers[question.id].orEmpty().any(String::isNotBlank)
                            val marked = question.id in questionDraft.marked
                            val selected = assetId == asset.id && question.id == draft.currentQuestionId
                            Surface(onClick = {
                                finishInput()
                                if (state.setSession != null) model.switchPassage(assetId, question.id) else model.jump(question.id)
                            }, enabled = !state.busy, shape = CircleShape,
                                color = if (answered) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surface,
                                border = BorderStroke(if (selected) 2.dp else 1.dp,
                                    if (selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant),
                                modifier = Modifier.size(46.dp).testTag(if (state.setSession != null) "set-jump-${question.displayNumber}" else "jump-${question.id}").semantics {
                                    contentDescription = "第 ${question.displayNumber} 题，${if (answered) "已答" else "未答"}${if (marked) "，已标记" else ""}"
                                }) {
                                Box(contentAlignment = Alignment.Center) { Text(question.displayNumber + if (marked) "·" else "", fontWeight = FontWeight.Medium) }
                            }
                        }
                    }
                }
                if (!dualPane && typing) PracticeTabs(draft, state.busy) { finishInput(); model.pane(it) }
            }
            Column(Modifier.weight(1f).fillMaxWidth()) {
                if (!dualPane && !typing) PracticeTabs(draft, state.busy) { finishInput(); model.pane(it) }
                // Keep the focused questions subtree at the same composition location
                // when the IME takes the available height across the dual-pane boundary.
                Row(Modifier.weight(1f).fillMaxWidth().then(if (dualPane) Modifier.testTag("dual-pane") else Modifier)) {
                    if (dualPane || draft.pane == "passage") key("passage", asset.id) {
                        AnnotatedPassagePane(asset, passageState, annotations, Modifier.weight(1f).fillMaxHeight())
                    }
                    if (dualPane) VerticalDivider()
                    if (dualPane || draft.pane == "questions") key("questions", asset.id) {
                        QuestionPane(asset, draft, state.busy, questionsState, model, Modifier.weight(1f).fillMaxHeight())
                    }
                }
            }
        }
    }
    if (confirmSubmit) {
        val total = if (state.setSession != null) 40 else asset.questions.size
        val answered = state.setSession?.draft?.answeredCount ?: draft.answers.values.count { it.any(String::isNotBlank) }
        val unanswered = total - answered
        AlertDialog(onDismissRequest = { confirmSubmit = false }, title = { Text(if (state.setSession != null) "提交整套练习？" else "提交这篇练习？") },
            text = { Text(if (state.setSession != null) "已答 $answered / $total，还有 $unanswered 道题未作答。提交后整套保存为一条历史记录，可查看三篇原文、答案与解析。" else if (unanswered > 0) "还有 $unanswered 道题未作答。提交后可查看答案与解析，本次练习将保存到历史记录。" else "所有题目都已作答。提交后可查看答案与解析。",
                modifier = Modifier.verticalScroll(rememberScrollState()).testTag("submit-message")) },
            confirmButton = { Button(onClick = { confirmSubmit = false; model.submit() }, modifier = Modifier.testTag("confirm-submit")) { Text("确认提交") } },
            dismissButton = { TextButton(onClick = { confirmSubmit = false }) { Text("继续作答") } })
    }
}

@Composable
private fun PracticeTabs(draft: Draft, busy: Boolean, onPane: (String) -> Unit) {
    TabRow(selectedTabIndex = if (draft.pane == "passage") 0 else 1, containerColor = MaterialTheme.colorScheme.background) {
        Tab(selected = draft.pane == "passage", onClick = { onPane("passage") }, enabled = !busy,
            text = { Text("原文") }, modifier = Modifier.testTag("pane-passage"))
        Tab(selected = draft.pane == "questions", onClick = { onPane("questions") }, enabled = !busy,
            text = { Text("题目") }, modifier = Modifier.testTag("pane-questions"))
    }
}

@Composable
private fun PersistScroll(pane: String, list: LazyListState, model: EvoViewModel, assetId: String) {
    LaunchedEffect(list) {
        snapshotFlow { if (list.isScrollInProgress) null else list.firstVisibleItemIndex to list.firstVisibleItemScrollOffset }
            .filterNotNull().distinctUntilChanged().collect { (index, offset) -> model.scroll(pane, index, offset, assetId) }
    }
}

@Composable
private fun QuestionPane(asset: ReadingAsset, draft: Draft, busy: Boolean, list: LazyListState, model: EvoViewModel, modifier: Modifier) {
    var viewportHeight by remember { mutableIntStateOf(0) }
    LazyColumn(modifier.fillMaxWidth().onSizeChanged { viewportHeight = it.height }.testTag("question-list"), state = list,
        contentPadding = PaddingValues(20.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        asset.groups.forEach { group ->
            item(key = "header-${group.id}") {
                Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    group.blocks.forEach { RichBlock(it) }
                }
            }
            if (group.sharedSelection) {
                item(key = group.id) { SharedChoiceCard(group, draft, busy, model) }
            } else {
                items(group.questions, key = { it.id }) { question ->
                    QuestionCard(group, question, draft, busy, model, viewportHeight)
                }
            }
        }
        item { Text("检查完成后，点击上方“提交练习”。", style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(vertical = 20.dp)) }
    }
}

@Composable
private fun MarkButton(question: Question, draft: Draft, busy: Boolean, model: QuestionActions) {
    TextButton(onClick = { model.mark(question.id) }, enabled = !busy,
        modifier = Modifier.testTag("mark-${question.id}").semantics { contentDescription = "标记第 ${question.displayNumber} 题" }) {
        Text(if (question.id in draft.marked) "已标记" else "待检查")
    }
}

@Composable
@OptIn(ExperimentalLayoutApi::class)
internal fun QuestionCard(group: QuestionGroup, question: Question, draft: Draft, busy: Boolean, model: QuestionActions, viewportHeight: Int) {
    val focus = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    fun finishInput() { focus.clearFocus(); keyboard?.hide() }
    var choose by remember(question.id) { mutableStateOf(false) }
    var focused by remember { mutableStateOf(false) }
    val bringIntoView = remember { BringIntoViewRequester() }
    val imeVisible = WindowInsets.isImeVisible
    LaunchedEffect(focused, viewportHeight, imeVisible, busy, draft.currentQuestionId) {
        // Android 8 can restore a field's focus after clearFocus. A resize while
        // dismissing the IME must not pull the list back after a question jump.
        if (focused && imeVisible && !busy && draft.currentQuestionId == question.id) {
            withFrameNanos { }
            bringIntoView.bringIntoView()
        }
    }
    val answer = draft.answers[question.id]?.firstOrNull().orEmpty()
    // The source flag governs shared banks; independent radios can repeat TRUE,
    // FALSE, NOT GIVEN or a letter across different questions.
    val independentChoices = group.kind in setOf("true_false_not_given", "yes_no_not_given", "single_choice")
    val usedOptions = if (group.allowOptionReuse || independentChoices) emptySet() else group.questions.filter { it.id != question.id }
        .flatMap { draft.answers[it.id].orEmpty() }.toSet()
    OutlinedCard(Modifier.fillMaxWidth().testTag("question-${question.id}"), shape = RoundedCornerShape(16.dp),
        colors = CardDefaults.outlinedCardColors(containerColor = MaterialTheme.colorScheme.surface)) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
                Pill("Q${question.displayNumber}")
                MarkButton(question, draft, busy, model)
            }
            Text(question.prompt, style = MaterialTheme.typography.bodyLarge)
            when {
                question.control == "text" -> OutlinedTextField(value = answer, onValueChange = { model.answer(question.id, it) }, enabled = !busy,
                    modifier = Modifier.fillMaxWidth().bringIntoViewRequester(bringIntoView).onFocusChanged {
                        focused = it.isFocused
                        if (it.isFocused) model.focusQuestion(question.id)
                    }.testTag("answer-${question.id}"), label = { Text("填写第 ${question.displayNumber} 空") },
                    // Multiline fields can make OEM keyboards offer Return even
                    // when Done is requested. Reading answers are short entries.
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { finishInput() }))
                question.options.size > 4 -> OutlinedButton(onClick = { finishInput(); choose = true }, enabled = !busy,
                    modifier = Modifier.fillMaxWidth().testTag("answer-${question.id}")) {
                    val option = question.options.find { it.value == answer }
                    Text(if (option == null) "选择答案 ▾" else "${option.value}  ${option.label}", Modifier.padding(vertical = 6.dp))
                }
                else -> question.options.forEach { option ->
                    Row(Modifier.fillMaxWidth().selectable(selected = answer == option.value, enabled = !busy && option.value !in usedOptions, role = Role.RadioButton,
                        onClick = { finishInput(); model.answer(question.id, option.value) }).testTag("option-${question.id}-${option.value}"),
                        verticalAlignment = Alignment.CenterVertically) {
                        RadioButton(selected = answer == option.value, onClick = null, enabled = !busy && option.value !in usedOptions, modifier = Modifier.padding(8.dp))
                        Text(if (option.value == option.label) option.label else "${option.value}  ${option.label}", Modifier.padding(vertical = 10.dp).weight(1f))
                    }
                }
            }
            if (answer.isNotEmpty()) TextButton(onClick = { model.answer(question.id, "") }, enabled = !busy) { Text("清除答案") }
        }
    }
    if (choose) {
        AlertDialog(onDismissRequest = { choose = false }, title = { Text("第 ${question.displayNumber} 题 · 选择答案") },
            text = {
                LazyColumn(Modifier.testTag("choice-list")) {
                    items(question.options, key = { it.value }) { option ->
                        TextButton(onClick = { model.answer(question.id, option.value); choose = false }, enabled = option.value !in usedOptions,
                            modifier = Modifier.fillMaxWidth().testTag("option-${question.id}-${option.value}")) {
                            Text("${option.value}  ${option.label}${if (option.value in usedOptions) "（已用于其他题）" else ""}", Modifier.fillMaxWidth().padding(vertical = 6.dp))
                        }
                    }
                }
            }, confirmButton = { TextButton(onClick = { choose = false }) { Text("取消") } })
    }
}

@Composable
internal fun SharedChoiceCard(group: QuestionGroup, draft: Draft, busy: Boolean, model: QuestionActions) {
    val selected = group.questions.flatMap { draft.answers[it.id].orEmpty() }.filter(String::isNotBlank).toSet()
    OutlinedCard(Modifier.fillMaxWidth().testTag("shared-${group.id}"), colors = CardDefaults.outlinedCardColors(containerColor = MaterialTheme.colorScheme.surface)) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("选择 ${group.selectionLimit} 项 · 已选 ${selected.size} 项", style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.primary)
            group.options.forEach { option ->
                val checked = option.value in selected
                val enabled = !busy && (checked || selected.size < group.selectionLimit)
                Row(Modifier.fillMaxWidth().selectable(checked, enabled = enabled, role = Role.Checkbox,
                    onClick = { model.selectMany(group, option.value) }).testTag("shared-${group.id}-${option.value}"), verticalAlignment = Alignment.CenterVertically) {
                    Checkbox(checked = checked, onCheckedChange = null, enabled = enabled, modifier = Modifier.padding(8.dp))
                    Text("${option.value}  ${option.label}", Modifier.weight(1f).padding(vertical = 10.dp))
                }
            }
            group.questions.forEach { question ->
                Row(verticalAlignment = Alignment.CenterVertically) { Text("Q${question.displayNumber}"); MarkButton(question, draft, busy, model) }
            }
        }
    }
}
