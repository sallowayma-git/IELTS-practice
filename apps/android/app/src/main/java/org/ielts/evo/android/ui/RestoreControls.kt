package org.ielts.evo.android.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import org.ielts.evo.android.domain.BackupCounts

private fun BackupCounts.description() = "${drafts} 份单篇草稿、${attempts} 条单篇历史、${annotations} 条批注、${annotationVersions} 个文章版本、${setDrafts} 份套题草稿、${setAttempts} 条套题历史、${mistakeSources} 份错题来源、${mistakes} 条错题、${reviewDrafts} 份重练草稿、${reviewAttempts} 次重练结果、${vocabulary} 条词汇、${dictationDrafts} 份听写草稿、${dictationAttempts} 次听写结果、${vocabularyStudy} 次词汇计时"

@Composable
fun RestoreControls(model: RestoreViewModel, exportBusy: Boolean) {
    val state by model.state.collectAsStateWithLifecycle()
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { model.selected(it?.toString()) }
    LaunchedEffect(state.requestId, state.phase) {
        val id = state.requestId
        if (id != null && model.claimPicker(id)) {
            try { launcher.launch(arrayOf("application/zip", "application/x-zip-compressed", "application/octet-stream")) }
            catch (_: android.content.ActivityNotFoundException) { model.pickerUnavailable() }
        }
    }
    Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth().testTag("restore-section")) {
        OutlinedButton(onClick = model::start, enabled = !state.busy && !exportBusy, modifier = Modifier.testTag("backup-restore")) {
            Text(if (state.phase == RestorePhase.FAILED) "重新选择备份" else "选择备份并恢复")
        }
        if (state.phase in setOf(RestorePhase.INITIALIZING, RestorePhase.READING, RestorePhase.RESTORING))
            LinearProgressIndicator(Modifier.fillMaxWidth().testTag("restore-progress"))
        state.message?.let { Text(it, modifier = Modifier.testTag("restore-status").semantics { liveRegion = LiveRegionMode.Polite },
            color = if (state.phase == RestorePhase.FAILED) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant) }
        state.preview?.let { preview ->
            Column(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.testTag("restore-preview")) {
                Text("备份预览", style = MaterialTheme.typography.titleMedium)
                Text("兼容：备份格式 ${preview.manifest.formatVersion} · 数据库 ${preview.manifest.databaseVersion}")
                Text("来源版本：${preview.manifest.versionName}（${preview.manifest.versionCode}）\n备份时间：${preview.manifest.exportedAt}")
                Text("备份中：${preview.manifest.counts.description()}", Modifier.testTag("restore-backup-counts"))
                Text("将恢复：${preview.targetCounts.description()}", Modifier.testTag("restore-target-counts"))
                if (preview.manifest.formatVersion < 3) Text("旧备份将从原历史补齐错题；本机现有错题及全部重练记录将被替换。")
                if (preview.manifest.formatVersion < 4) Text("此旧备份不含词汇：恢复后将清空本机词汇及其收藏语境。", color = MaterialTheme.colorScheme.error)
                if (preview.manifest.formatVersion < 5) Text("此旧备份不含听写：恢复后将清空本机全部听写草稿和结果。", color = MaterialTheme.colorScheme.error)
                if (preview.manifest.formatVersion < 6) Text("此旧备份不含词汇计时：恢复后将清空本机全部查词和词条详情计时。", color = MaterialTheme.colorScheme.error)
                Text("本机当前：${preview.local.counts.description()}", Modifier.testTag("restore-local-counts"))
                Text("恢复将完整覆盖本机学习数据。请先导出当前数据，以便需要时自行恢复。外观设置保留。")
                if (preview.manifest.formatVersion == 1)
                    Text("旧格式备份不含套题记录：恢复后将清空本机套题草稿和套题历史。", color = MaterialTheme.colorScheme.error)
                if (preview.manifest.counts == BackupCounts(0, 0, 0, 0))
                    Text("这是空备份：恢复后将清空全部草稿、历史、批注、文章版本、错题、重练记录、词汇、听写和词汇计时。", color = MaterialTheme.colorScheme.error)
                Button(onClick = model::requestConfirmation, enabled = state.phase == RestorePhase.PREVIEW,
                    modifier = Modifier.testTag("restore-review-confirm")) { Text("恢复此备份") }
                TextButton(onClick = model::cancel, enabled = state.phase == RestorePhase.PREVIEW,
                    modifier = Modifier.testTag("restore-cancel")) { Text("取消恢复") }
            }
        }
        if (state.phase == RestorePhase.READING && state.preview == null)
            TextButton(onClick = model::cancel, modifier = Modifier.testTag("restore-cancel-reading")) { Text("取消读取") }
    }
    if (state.phase == RestorePhase.CONFIRM) AlertDialog(onDismissRequest = model::dismissConfirmation,
        title = { Text("确认完整覆盖学习数据？") },
        text = { Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text("本机现有数据：${state.preview!!.local.counts.description()}。")
            Text("将替换为备份中的：${state.preview!!.targetCounts.description()}。")
            if (state.preview!!.manifest.formatVersion < 4)
                Text("此旧备份不含词汇，本机词汇及其收藏语境将全部清空。", color = MaterialTheme.colorScheme.error)
            if (state.preview!!.manifest.formatVersion < 5)
                Text("此旧备份不含听写，本机全部听写草稿和结果将清空。", color = MaterialTheme.colorScheme.error)
            if (state.preview!!.manifest.formatVersion < 6)
                Text("此旧备份不含词汇计时，本机全部查词和词条详情计时将清空。", color = MaterialTheme.colorScheme.error)
            if (state.preview!!.manifest.formatVersion == 1)
                Text("此旧备份不含套题数据，现有套题草稿和套题历史将全部清空。", color = MaterialTheme.colorScheme.error)
            Text(if (state.preview!!.manifest.counts == BackupCounts(0, 0, 0, 0)) "空备份将清空全部学习数据。"
                else "当前草稿、历史、批注、错题、全部重练记录、词汇、听写和词汇计时将被覆盖。此操作无法自动撤销，外观设置保留。")
        } },
        confirmButton = { TextButton(onClick = model::restore, modifier = Modifier.testTag("restore-confirm")) { Text("确认覆盖并恢复") } },
        dismissButton = { TextButton(onClick = model::dismissConfirmation, modifier = Modifier.testTag("restore-confirm-cancel")) { Text("返回核对") } })
}
