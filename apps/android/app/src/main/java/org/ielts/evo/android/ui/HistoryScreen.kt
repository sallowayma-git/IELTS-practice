package org.ielts.evo.android.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun HistoryScreen(state: EvoUiState, model: EvoViewModel) {
    val management = state.historyManagement
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        LazyColumn(Modifier.widthIn(max = 900.dp).fillMaxSize().testTag("history-list"),
            contentPadding = PaddingValues(24.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            item {
                Eyebrow("YOUR PROGRESS")
                Spacer(Modifier.height(12.dp))
                Text("每一次，都算数。", style = MaterialTheme.typography.headlineLarge, fontWeight = FontWeight.SemiBold)
                Text("${state.history.size} 次练习记录", Modifier.padding(top = 10.dp).testTag("history-count"),
                    color = MaterialTheme.colorScheme.onSurfaceVariant)
                management.notice?.let { Text(it, Modifier.padding(top = 8.dp).testTag("history-notice"), color = MaterialTheme.colorScheme.primary) }
                if (state.history.isNotEmpty()) {
                    if (management.managing) {
                        Text("已选择 ${management.selectedIds.size} 条", Modifier.padding(top = 12.dp).testTag("history-selection-count"))
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            TextButton(onClick = model::toggleAllHistory, enabled = !state.busy, modifier = Modifier.testTag("history-select-all")) {
                                Text(if (management.selectedIds.size == state.history.size) "取消全选" else "全选")
                            }
                            TextButton(onClick = model::finishHistoryManagement, enabled = !state.busy, modifier = Modifier.testTag("history-manage-done")) { Text("完成") }
                            Button(onClick = { model.requestHistoryDelete() }, enabled = !state.busy && management.selectedIds.isNotEmpty(),
                                modifier = Modifier.testTag("history-delete-selected")) { Text("删除所选") }
                        }
                    } else TextButton(onClick = model::manageHistory, enabled = !state.busy, modifier = Modifier.testTag("history-manage")) { Text("管理") }
                }
            }
            if (state.history.isEmpty()) item {
                Card(Modifier.fillMaxWidth().padding(top = 28.dp).testTag("history-empty")) {
                    Column(Modifier.padding(24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        Text("你的第一篇，正在等你。", style = MaterialTheme.typography.titleLarge)
                        Text("完成一篇练习后，可以在这里回顾答案和解析。")
                        Button(onClick = { model.navigate(Screen.LIBRARY) }) { Text("去题库") }
                    }
                }
            }
            items(state.history, key = { it.key }) { attempt ->
                val tagId = if (attempt.kind == "set") attempt.key else attempt.id
                val checked = attempt.key in management.selectedIds
                OutlinedCard(onClick = {
                    if (management.managing) model.toggleHistorySelection(attempt.id, attempt.kind) else model.review(attempt.id, attempt.kind)
                }, enabled = !state.busy, modifier = Modifier.fillMaxWidth().testTag("history-${tagId}").semantics {
                    if (management.managing) { selected = checked; role = Role.Checkbox }
                }) {
                    Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        if (management.managing) Row(verticalAlignment = Alignment.CenterVertically) {
                            Checkbox(checked = checked, onCheckedChange = { model.toggleHistorySelection(attempt.id, attempt.kind) }, enabled = !state.busy,
                                modifier = Modifier.testTag("history-select-${tagId}").semantics {
                                    contentDescription = "选择 ${attempt.title}，${dateLabel(attempt.submittedAt)}"
                                })
                            Text(dateLabel(attempt.submittedAt), style = MaterialTheme.typography.labelMedium)
                        } else FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.Center) {
                            Text(dateLabel(attempt.submittedAt), Modifier.align(Alignment.CenterVertically), style = MaterialTheme.typography.labelMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant)
                            TextButton(onClick = { model.requestHistoryDelete(attempt.id, attempt.kind) }, enabled = !state.busy,
                                modifier = Modifier.testTag("history-delete-${tagId}").semantics {
                                    contentDescription = "删除 ${attempt.title}，${dateLabel(attempt.submittedAt)}"
                                }) { Text("删除") }
                        }
                        Text(if (attempt.kind == "set") "套题" else "单篇", style = MaterialTheme.typography.labelMedium)
                        Text(attempt.title, style = MaterialTheme.typography.titleMedium)
                        FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            Text("${scoreLabel(attempt.correct)} / ${scoreLabel(attempt.total)} 题正确", color = MaterialTheme.colorScheme.primary, fontWeight = FontWeight.SemiBold)
                            Text("${durationLabel(attempt.durationMs)}${if (management.managing) "" else "  ·  查看复盘"}", style = MaterialTheme.typography.bodyMedium)
                        }
                    }
                }
            }
        }
    }
    if (management.pending.isNotEmpty()) AlertDialog(
        onDismissRequest = model::cancelHistoryDelete,
        title = { Text(if (management.pending.size == 1) "删除这条练习记录？" else "删除 ${management.pending.size} 条练习记录？") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                management.pending.singleOrNull()?.let { Text(it.title); Text(dateLabel(it.submittedAt)) }
                Text("所选记录及其答案和复盘将被永久删除，无法恢复。其他练习记录、草稿与文章批注会保留。")
                management.error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("history-delete-error")) }
                if (state.busy) Text("正在删除…")
            }
        },
        confirmButton = { TextButton(onClick = { model.deleteHistory() }, enabled = !state.busy,
            modifier = Modifier.testTag("history-confirm-delete")) { Text(if (management.error == null) "确认删除" else "重试删除") } },
        dismissButton = { TextButton(onClick = model::cancelHistoryDelete, enabled = !state.busy,
            modifier = Modifier.testTag("history-cancel-delete")) { Text("保留记录") } },
    )
}
