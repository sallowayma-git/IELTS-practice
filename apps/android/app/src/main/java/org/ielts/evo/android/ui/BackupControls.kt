package org.ielts.evo.android.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle

@Composable
fun BackupControls(model: BackupViewModel, restores: RestoreViewModel) {
    val state by model.state.collectAsStateWithLifecycle()
    val restoreState by restores.state.collectAsStateWithLifecycle()
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/zip")) { uri ->
        model.selected(uri?.toString())
    }
    LaunchedEffect(state.requestId, state.phase) {
        val id = state.requestId
        if (id != null && model.claimPicker(id)) {
            try { launcher.launch(state.fileName) }
            catch (_: android.content.ActivityNotFoundException) { model.pickerUnavailable() }
        }
    }
    Column(verticalArrangement = Arrangement.spacedBy(12.dp), modifier = Modifier.fillMaxWidth().testTag("backup-section")) {
        Text("学习数据备份", style = MaterialTheme.typography.titleMedium)
        Text("导出或完整恢复单篇与套题草稿、练习历史、批注、文章版本、错题、重练记录、词汇本、听写及词汇计时，不包含外观设置和内置词典。备份文件未加密，请保存到可信位置。恢复前可预览数量和兼容性，确认后将覆盖本机学习数据。新备份需要支持学习统计的应用版本。",
            style = MaterialTheme.typography.bodyMedium)
        Button(onClick = model::start, enabled = !state.busy && !restoreState.busy, modifier = Modifier.testTag("backup-export")) {
            Text(if (state.phase == BackupPhase.FAILED) "重新导出备份" else "导出备份")
        }
        if (state.busy) LinearProgressIndicator(Modifier.fillMaxWidth().testTag("backup-progress"))
        state.message?.let { Text(it, modifier = Modifier.testTag("backup-status").semantics { liveRegion = LiveRegionMode.Polite },
            color = if (state.phase == BackupPhase.FAILED) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant) }
        RestoreControls(restores, state.busy)
    }
}
