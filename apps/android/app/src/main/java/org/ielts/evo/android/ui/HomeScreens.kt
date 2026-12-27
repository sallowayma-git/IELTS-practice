package org.ielts.evo.android.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.ielts.evo.android.BuildConfig

@Composable
fun LibraryScreen(state: EvoUiState, model: EvoViewModel) {
    val focus = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    val visible = state.assets.filter { (state.category == "全部" || it.category == state.category) && it.title.contains(state.query.trim(), ignoreCase = true) }
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        LazyColumn(Modifier.widthIn(max = 900.dp).fillMaxSize().testTag("library-list"),
            contentPadding = PaddingValues(24.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            item {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                    Eyebrow("IELTS EVO  /  READING")
                    Pill("离线可用")
                }
                Spacer(Modifier.height(26.dp))
                Text("今天，读懂一篇。", style = MaterialTheme.typography.headlineLarge, fontWeight = FontWeight.SemiBold)
                Spacer(Modifier.height(10.dp))
                Text("从一篇文章开始，慢慢积累理解的力量。", color = MaterialTheme.colorScheme.onSurfaceVariant,
                    style = MaterialTheme.typography.bodyMedium)
                Spacer(Modifier.height(22.dp))
                Surface(shape = RoundedCornerShape(18.dp), color = MaterialTheme.colorScheme.primaryContainer) {
                    Row(Modifier.fillMaxWidth().padding(20.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        Column(Modifier.weight(1f)) { Text("${state.assets.size} 篇精选", fontWeight = FontWeight.Bold, style = MaterialTheme.typography.titleMedium, modifier = Modifier.testTag("library-passage-count")); Text("P1 · P2 · P3", style = MaterialTheme.typography.bodySmall) }
                        Column(Modifier.weight(1f)) { Text("${state.assets.sumOf { it.questions.size }} 道题", fontWeight = FontWeight.Bold, style = MaterialTheme.typography.titleMedium, modifier = Modifier.testTag("library-question-count")); Text("覆盖核心题型", style = MaterialTheme.typography.bodySmall) }
                        Column(Modifier.weight(1f)) { Text("${state.history.size} 次", fontWeight = FontWeight.Bold, style = MaterialTheme.typography.titleMedium, modifier = Modifier.testTag("library-attempt-count")); Text("已完成练习", style = MaterialTheme.typography.bodySmall) }
                    }
                }
            }
            item {
                TabRow(selectedTabIndex = if (state.librarySets) 1 else 0) {
                    Tab(selected = !state.librarySets, onClick = { model.librarySets(false) }, text = { Text("单篇") }, modifier = Modifier.testTag("library-singles"))
                    Tab(selected = state.librarySets, onClick = { focus.clearFocus(); keyboard?.hide(); model.librarySets(true) }, text = { Text("套题") }, modifier = Modifier.testTag("library-sets"))
                }
            }
            if (state.librarySets) {
                items(state.sets, key = { it.definition.id }) { set ->
                    val draft = state.setDrafts[set.definition.id]
                    val completed = state.history.count { it.kind == "set" && it.assetId == set.definition.id }
                    Card(Modifier.fillMaxWidth(), shape = RoundedCornerShape(20.dp)) {
                        Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                            Text(set.definition.title, style = MaterialTheme.typography.titleLarge)
                            Text("三篇 · 40 道题 · 统一计时", style = MaterialTheme.typography.labelLarge)
                            set.assets.forEachIndexed { i, asset -> Text("${i + 1}. ${asset.title}") }
                            Text(if (draft != null) "已答 ${draft.answeredCount} / 40 · ${durationLabel(draft.durationMs)}"
                                else if (completed > 0) "已完成 $completed 次" else "未开始", modifier = Modifier.testTag("set-status-${set.definition.id}"))
                            Button(onClick = { model.openSet(set.definition.id) }, enabled = !state.busy,
                                modifier = Modifier.testTag("open-${set.definition.id}")) { Text(if (draft != null) "继续套题" else "开始套题") }
                        }
                    }
                }
            } else {
            item {
                OutlinedTextField(value = state.query, onValueChange = model::search, label = { Text("搜索文章标题") },
                    singleLine = true, keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                    keyboardActions = KeyboardActions(onSearch = { focus.clearFocus(); keyboard?.hide() }),
                    modifier = Modifier.fillMaxWidth().testTag("library-search"), shape = RoundedCornerShape(14.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(top = 8.dp)) {
                    listOf("全部", "P1", "P2", "P3").forEach { category ->
                        FilterChip(selected = state.category == category, onClick = { model.category(category) }, label = { Text(category) },
                            modifier = Modifier.testTag("filter-$category"))
                    }
                }
            }
            if (visible.isEmpty()) item { Text("没有找到这篇文章，试试其他关键词。", Modifier.padding(vertical = 28.dp)) }
            items(visible, key = { it.id }) { asset ->
                val draft = state.drafts.any { it.assetId == asset.id }
                val attempts = state.history.count { it.kind == "passage" && it.assetId == asset.id }
                Card(shape = RoundedCornerShape(20.dp), colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surface),
                    modifier = Modifier.fillMaxWidth()) {
                    Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                            Eyebrow("${asset.category}  ·  ${asset.questions.size} 道题")
                            Text(if (draft) "草稿已保存" else if (attempts > 0) "已完成 $attempts 次" else "未开始",
                                color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.labelMedium,
                                modifier = Modifier.testTag("library-status-${asset.id}"))
                        }
                        Text(asset.title, style = MaterialTheme.typography.titleLarge, fontFamily = FontFamily.Serif, lineHeight = 30.sp)
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                            Text(when (asset.frequency) { "high" -> "高频文章"; "medium" -> "中频文章"; else -> "拓展练习" },
                                style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            Button(onClick = { model.open(asset.id) }, enabled = !state.busy, modifier = Modifier.testTag("open-${asset.id}")) {
                                Text(if (draft) "继续练习" else if (attempts > 0) "再练一次" else "开始练习")
                            }
                        }
                    }
                }
            }
            }
            item { Text("精选内容来自 IELTS EVO · 阅读进度保存在本机", style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(vertical = 12.dp)) }
        }
    }
}

@Composable
fun SettingsScreen(state: EvoUiState, model: EvoViewModel, backups: BackupViewModel, restores: RestoreViewModel) {
    LazyColumn(Modifier.fillMaxSize().testTag("settings-list"), contentPadding = PaddingValues(24.dp), verticalArrangement = Arrangement.spacedBy(20.dp)) {
        item { Eyebrow("MAKE IT YOURS"); Spacer(Modifier.height(12.dp)); Text("显示与关于", style = MaterialTheme.typography.headlineLarge) }
        item { BackupControls(backups, restores) }
        item {
            Text("外观", style = MaterialTheme.typography.titleMedium)
            listOf("system" to "跟随系统", "light" to "浅色", "dark" to "深色").forEach { (value, label) ->
                Row(verticalAlignment = Alignment.CenterVertically) {
                    RadioButton(selected = state.theme == value, onClick = { model.theme(value) }, modifier = Modifier.testTag("theme-$value"))
                    TextButton(onClick = { model.theme(value) }) { Text(label) }
                }
            }
        }
        item {
            HorizontalDivider()
            Spacer(Modifier.height(20.dp))
            Text("IELTS EVO · Android 预览版", style = MaterialTheme.typography.titleMedium)
            Text("${BuildConfig.VERSION_NAME} · 离线阅读\n\n文章、答案与解析随应用提供。练习记录保存在本机，可手动导出备份。卸载应用会移除本机记录，请妥善保存已导出的备份。",
                Modifier.padding(top = 12.dp), style = MaterialTheme.typography.bodyMedium)
            Text("源自 IELTS EVO（GPL-3.0）。来源版本：ca4f15bd497a。开源许可随应用打包，完整声明见项目 THIRD_PARTY_NOTICES.md。",
                Modifier.padding(top = 16.dp), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}
