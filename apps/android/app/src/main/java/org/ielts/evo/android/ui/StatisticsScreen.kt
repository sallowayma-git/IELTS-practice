package org.ielts.evo.android.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.grid.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import java.util.Locale
import org.ielts.evo.android.domain.*

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun RecordsScreen(state: EvoUiState, reading: EvoViewModel, model: StatisticsViewModel) {
    val statistics by model.state.collectAsStateWithLifecycle()
    val pages = rememberSaveableStateHolder()
    Column(Modifier.fillMaxSize()) {
        FlowRow(Modifier.padding(horizontal = 24.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            FilterChip(!statistics.history, { model.tab(false) }, label = { Text("学习统计") }, modifier = Modifier.testTag("records-statistics-tab"))
            FilterChip(statistics.history, { model.tab(true) }, label = { Text("练习历史") }, modifier = Modifier.testTag("records-history-tab"))
        }
        pages.SaveableStateProvider(if (statistics.history) "history" else "statistics") {
            if (statistics.history) HistoryScreen(state, reading) else StatisticsScreen(statistics, model)
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun StatisticsScreen(state: StatisticsUiState, model: StatisticsViewModel) {
    var expanded by rememberSaveable { mutableStateOf(false) }
    BoxWithConstraints(Modifier.fillMaxSize()) {
    // Two 320 dp cards, 24 dp side padding and one 16 dp gap.
    val columns = if (maxWidth >= 704.dp) 2 else 1
    LazyVerticalGrid(columns = GridCells.Fixed(columns), modifier = Modifier.fillMaxSize().testTag("statistics-list"),
        contentPadding = PaddingValues(24.dp), horizontalArrangement = Arrangement.spacedBy(16.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        item(span = { GridItemSpan(maxLineSpan) }) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("学习统计", style = MaterialTheme.typography.headlineMedium, modifier = Modifier.semantics { heading() })
                FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    listOf(StatisticsRange.ALL to "累计", StatisticsRange.SEVEN_DAYS to "近 7 天", StatisticsRange.THIRTY_DAYS to "近 30 天").forEach { (range, label) ->
                        FilterChip(state.range == range, { model.range(range) }, label = { Text(label) }, modifier = Modifier.testTag("statistics-range-${range.name}"))
                    }
                }
                state.statistics?.let { result ->
                    Text((result.firstDate?.let { "$it 至 ${result.lastDate}" } ?: "全部保留记录 · 今天 ${result.lastDate}") + "\n设备时区：${result.zone}",
                        modifier = Modifier.testTag("statistics-dates"), style = MaterialTheme.typography.bodySmall)
                }
                if (state.loading) { LinearProgressIndicator(Modifier.fillMaxWidth()); Text("正在读取学习统计…", Modifier.testTag("statistics-loading")) }
                state.error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("statistics-error")); TextButton(onClick = model::reload) { Text("重试读取统计") } }
            }
        }
        state.statistics?.let { result ->
            item(span = { GridItemSpan(maxLineSpan) }) {
                StatisticsCard("已记录有效时长", "total", listOf(statisticsDuration(result.durationMs), "汇总已完成练习与词汇浏览。未完成练习另列；旧词汇浏览时长此前未记录。"))
            }
            if (result.reading.count + result.review.count + result.dictation.count + result.vocabularyCount + result.vocabularyViews == 0) {
                item(span = { GridItemSpan(maxLineSpan) }) { Text("此范围暂无已完成学习或词汇记录。", Modifier.testTag("statistics-empty")) }
            }
            item { StatisticsCard("阅读", "reading", listOf("单篇完成 ${result.passageCount} 次 · 整套完成 ${result.setCount} 次", statisticsDuration(result.reading.durationMs), accuracy(result.reading))) }
            item { StatisticsCard("错题复习", "review", listOf("已提交独立复习 ${result.review.count} 次", statisticsDuration(result.review.durationMs), accuracy(result.review))) }
            item { StatisticsCard("词汇", "vocabulary", listOf("当前保留收藏 ${result.vocabularyCount} 条 · 已记录浏览 ${result.vocabularyViews} 次", statisticsDuration(result.vocabularyDurationMs), "正确率：不适用", "旧浏览时长：此前未记录")) }
            item { StatisticsCard("听写", "dictation", listOf("完成 ${result.dictation.count} 轮 · ${scoreLabel(result.dictation.total)} 词次", statisticsDuration(result.dictation.durationMs), accuracy(result.dictation))) }
            item(span = { GridItemSpan(maxLineSpan) }) {
                StatisticsCard("未完成练习（所有日期）", "unfinished", listOf(
                    "阅读 ${result.unfinishedReading.count} 份 · ${statisticsDuration(result.unfinishedReading.durationMs)}",
                    "错题复习 ${result.unfinishedReview.count} 份 · ${statisticsDuration(result.unfinishedReview.durationMs)}",
                    "听写 ${result.unfinishedDictation.count} 轮 · ${statisticsDuration(result.unfinishedDictation.durationMs)}",
                    "仅显示已保存时长，不进入以上完成量、时长或正确率。听写中部分已答词仍属于未完成轮次。"))
            }
            item(span = { GridItemSpan(maxLineSpan) }) {
                TextButton(onClick = model::requestClear, enabled = !state.busy && !state.operation,
                    modifier = Modifier.testTag("statistics-clear-lookup")) { Text("清除查词计时（所有日期 ${result.lookupRecordCount} 条）") }
            }
        }
        item(span = { GridItemSpan(maxLineSpan) }) {
            Column {
                TextButton(onClick = { expanded = !expanded }, modifier = Modifier.testTag("statistics-rules").semantics { stateDescription = if (expanded) "已展开" else "已收起" }) { Text(if (expanded) "收起统计口径" else "展开统计口径") }
                if (expanded) Text("近 7 天与近 30 天包含今天，按设备当前时区自然日计算。练习按提交日、收藏按首次创建日、词汇浏览按最后保存日归属；跨日记录整体归入该日。\n\n每次独立重练都计入；同一记录的保存重试和续练只计一次。正确率为保存的正确分值合计除以总分值合计，不平均各次百分比，也不重新评分。整套阅读时长只计一次。分母为零显示暂无成绩。\n\n词汇仅统计前台可交互的已命中释义与收藏详情浏览，排除等待、编辑、遮挡与后台时间。总览只汇总有记录的时长。\n\n数据按现存记录重算。删除阅读历史不删除独立复习和听写；删除错题同步移除其复习结果；删除收藏同步移除关联详情计时，独立查词计时保留。恢复备份后按恢复后的记录计算。",
                    modifier = Modifier.testTag("statistics-rules-content"), style = MaterialTheme.typography.bodyMedium)
            }
        }
    }
    }
    if (state.confirmingClear) AlertDialog(onDismissRequest = model::cancelClear,
        title = { Text("清除全部查词计时？") }, text = { Column(Modifier.verticalScroll(rememberScrollState())) {
            Text("将删除所有独立查词浏览记录与时长，包含当前日期筛选以外的数据。收藏词条及其详情计时会保留。此操作无法撤销。")
            state.clearError?.let { Text(it, color = MaterialTheme.colorScheme.error) }
        } }, confirmButton = { TextButton(onClick = model::clear, enabled = !state.busy && !state.operation, modifier = Modifier.testTag("statistics-confirm-clear")) { Text("清除所有日期的查词计时") } },
        dismissButton = { TextButton(onClick = model::cancelClear, enabled = !state.busy) { Text("保留计时") } })
}

@Composable
private fun StatisticsCard(title: String, tag: String, lines: List<String>) {
    OutlinedCard(Modifier.fillMaxWidth().testTag("statistics-$tag")) {
        Column(Modifier.padding(20.dp).semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(title, style = MaterialTheme.typography.titleLarge, modifier = Modifier.semantics { heading() })
            lines.forEach { Text(it) }
        }
    }
}

internal fun statisticsDuration(ms: Long): String = "${ms / 3_600_000} 小时 ${(ms / 60_000) % 60} 分 ${(ms / 1000) % 60} 秒"
private fun accuracy(value: PracticeStatistics): String = value.accuracy?.let {
    "正确率 ${String.format(Locale.getDefault(), "%.1f", it * 100)}%（${scoreLabel(value.correct)} / ${scoreLabel(value.total)}）"
} ?: "正确率：暂无成绩"
