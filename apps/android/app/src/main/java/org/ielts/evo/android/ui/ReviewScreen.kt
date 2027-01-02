package org.ielts.evo.android.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import org.ielts.evo.android.domain.Attempt
import org.ielts.evo.android.domain.SetAttempt
import kotlin.math.roundToInt

@Composable
@OptIn(ExperimentalLayoutApi::class)
fun ReviewScreen(attempt: Attempt, model: EvoViewModel, annotations: AnnotationViewModel, set: SetAttempt? = null,
    onHistory: () -> Unit) {
    var showPassage by androidx.compose.runtime.saveable.rememberSaveable(attempt.id) { mutableStateOf(false) }
    Column(Modifier.fillMaxSize()) {
        FlowRow(Modifier.fillMaxWidth().padding(horizontal = 12.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            TextButton(onClick = onHistory, modifier = Modifier.testTag("review-history")) { Text("‹ 历史记录") }
            TextButton(onClick = { showPassage = !showPassage }, modifier = Modifier.testTag("review-toggle-passage")) { Text(if (showPassage) "答案对照" else "查看原文") }
        }
        set?.let { whole ->
            FlowRow(Modifier.fillMaxWidth().padding(horizontal = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                whole.snapshot.assets.forEachIndexed { i, asset ->
                    FilterChip(selected = asset.id == attempt.asset.id, onClick = { model.reviewPassage(asset.id) },
                        label = { Text("第 ${i + 1} 篇") }, modifier = Modifier.testTag("review-set-passage-${i + 1}"))
                }
            }
        }
        key(attempt.id, attempt.asset.id) {
        if (showPassage) {
            AnnotatedPassagePane(attempt.asset, rememberLazyListState(), annotations, Modifier.weight(1f))
        } else LazyColumn(Modifier.weight(1f).fillMaxWidth().testTag("review-list"), contentPadding = PaddingValues(24.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            item {
                set?.let { whole ->
                    Text(whole.snapshot.definition.title, style = MaterialTheme.typography.titleLarge, modifier = Modifier.semantics { heading() })
                    Text("${scoreLabel(whole.correct)} / 40", style = MaterialTheme.typography.displaySmall, modifier = Modifier.testTag("set-review-score").semantics { liveRegion = LiveRegionMode.Polite })
                    Text("正确率 ${(whole.correct / 40 * 100).roundToInt()}% · 总用时 ${durationLabel(whole.draft.durationMs)}")
                    whole.snapshot.assets.forEachIndexed { i, asset ->
                        val score = whole.scores.getValue(asset.id)
                        Text("第 ${i + 1} 篇 · ${asset.title}：${scoreLabel(score.correct)} / ${scoreLabel(score.total)}")
                    }
                    HorizontalDivider(Modifier.padding(vertical = 16.dp))
                }
                Eyebrow("PRACTICE COMPLETE")
                Text("练习完成", style = MaterialTheme.typography.headlineLarge, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(top = 10.dp).semantics { heading() })
                Text(attempt.asset.title, style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 10.dp, bottom = 20.dp))
                Surface(shape = RoundedCornerShape(20.dp), color = MaterialTheme.colorScheme.primaryContainer) {
                    Column(Modifier.fillMaxWidth().padding(24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        Text("${scoreLabel(attempt.score.correct)} / ${scoreLabel(attempt.score.total)}", style = MaterialTheme.typography.displaySmall,
                            color = MaterialTheme.colorScheme.onPrimaryContainer, modifier = Modifier.testTag("review-score").semantics { if (set == null) liveRegion = LiveRegionMode.Polite })
                        Text(if (set == null) "正确率 ${attempt.score.percentage}% · 用时 ${durationLabel(attempt.draft.durationMs)}" else "本篇正确率 ${attempt.score.percentage}%")
                        LinearProgressIndicator(progress = { attempt.score.accuracy.toFloat() }, modifier = Modifier.fillMaxWidth())
                        Text("${dateLabel(attempt.submittedAt)} · 本次结果已保存", style = MaterialTheme.typography.bodySmall)
                    }
                }
                Text("答案与解析", Modifier.padding(top = 24.dp), style = MaterialTheme.typography.titleLarge)
            }
            attempt.asset.groups.forEach { group ->
                item(key = "review-${group.id}") {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) { group.blocks.forEach { RichBlock(it) } }
                }
                items(group.questions, key = { it.id }) { question ->
                val comparison = attempt.score.comparisons.single { it.questionId == question.id }
                var expanded by remember(attempt.id, question.id) { mutableStateOf(false) }
                OutlinedCard(Modifier.fillMaxWidth()) {
                    Column(Modifier.padding(18.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                            Pill("Q${question.displayNumber}")
                            Text(if (comparison.isCorrect == true) "正确" else if (comparison.userAnswer.none(String::isNotBlank)) "未作答" else "需要复习",
                                color = if (comparison.isCorrect == true) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.error)
                        }
                        Text(question.prompt, style = MaterialTheme.typography.bodyMedium)
                        Text("你的答案：${comparison.userAnswer.filter(String::isNotBlank).joinToString("、").ifBlank { "未作答" }}")
                        Text("参考答案：${comparison.correctAnswer.joinToString(" / ")}", color = MaterialTheme.colorScheme.primary, fontWeight = FontWeight.SemiBold)
                        if (question.id in attempt.draft.marked) Text("作答时已标记待检查", style = MaterialTheme.typography.labelSmall)
                        if (question.explanation.isNotBlank()) {
                            TextButton(onClick = { expanded = !expanded }) { Text(if (expanded) "收起解析" else "查看解析") }
                            if (expanded) Text(question.explanation, style = MaterialTheme.typography.bodyLarge)
                        }
                    }
                }
            }
            }
            item { Button(onClick = { if (set != null) model.openSet(set.draft.setId) else model.open(attempt.asset.id) }, modifier = Modifier.fillMaxWidth().testTag("practice-again")) { Text("再练一次") } }
        }
        }
    }
}
