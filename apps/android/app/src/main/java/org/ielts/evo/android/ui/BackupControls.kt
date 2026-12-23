package org.ielts.evo.android.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle

@Composable
fun BackupControls(model: BackupViewModel) {
    val state by model.state.collectAsStateWithLifecycle()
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
        Text("导出已保存的草稿、练习历史、批注及关联文章版本，不包含外观设置。备份文件未加密，请保存到可信位置。本版本仅支持导出，恢复功能将在后续版本提供。",
            style = MaterialTheme.typography.bodyMedium)
        Button(onClick = model::start, enabled = !state.busy, modifier = Modifier.testTag("backup-export")) {
            Text(if (state.phase == BackupPhase.FAILED) "重新导出备份" else "导出备份")
        }
        if (state.busy) LinearProgressIndicator(Modifier.fillMaxWidth().testTag("backup-progress"))
        state.message?.let { Text(it, modifier = Modifier.testTag("backup-status"),
            color = if (state.phase == BackupPhase.FAILED) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant) }
    }
}
