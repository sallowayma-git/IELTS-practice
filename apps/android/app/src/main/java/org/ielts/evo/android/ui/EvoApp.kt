package org.ielts.evo.android.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.unit.dp
import androidx.compose.ui.semantics.*
import androidx.lifecycle.compose.collectAsStateWithLifecycle

@Composable
fun EvoApp(model: EvoViewModel, annotations: AnnotationViewModel, backups: BackupViewModel, restores: RestoreViewModel,
    mistakes: MistakeReviewViewModel? = null, vocabulary: VocabularyViewModel? = null, dictation: DictationViewModel? = null, statistics: StatisticsViewModel? = null) {
    val pages = rememberSaveableStateHolder()
    val state by model.state.collectAsStateWithLifecycle()
    val backupState by backups.state.collectAsStateWithLifecycle()
    val restoreState by restores.state.collectAsStateWithLifecycle()
    val mistakeState = mistakes?.state?.collectAsStateWithLifecycle()?.value
    val dictationState = dictation?.state?.collectAsStateWithLifecycle()?.value
    val vocabularyState = vocabulary?.state?.collectAsStateWithLifecycle()?.value
    val showPracticeHistory: () -> Unit = { statistics?.tab(true); model.navigate(Screen.HISTORY) }
    val dictationPracticing = state.screen == Screen.VOCABULARY && dictationState?.tab == true && dictationState.screen == DictationScreen.PRACTICE
    LaunchedEffect(state.screen) { mistakes?.visible(state.screen == Screen.MISTAKES) }
    LaunchedEffect(state.screen) { dictation?.visible(state.screen == Screen.VOCABULARY) }
    val focus = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    val annotationAsset = when (state.screen) {
        Screen.PRACTICE -> state.session?.asset
        Screen.REVIEW -> state.review?.asset
        Screen.MISTAKES -> mistakeState?.detail?.let { it.entry.original(it.source).asset }
        else -> null
    }
    LaunchedEffect(annotationAsset) { annotations.bind(annotationAsset) }
    LaunchedEffect(state.screen) {
        focus.clearFocus()
        keyboard?.hide()
    }
    EvoTheme(state.theme) {
      CompositionLocalProvider(LocalVocabulary provides vocabulary) {
        BackHandler(enabled = state.screen != Screen.LIBRARY) {
            if (!backupState.busy && !restoreState.busy) {
                if (state.screen == Screen.MISTAKES && mistakes != null) mistakes.back { model.navigate(Screen.LIBRARY) }
                else if (state.screen == Screen.VOCABULARY && dictationState?.tab == true) dictation?.back { model.navigate(Screen.LIBRARY) }
                else if (state.screen == Screen.REVIEW) showPracticeHistory()
                else model.back()
            }
        }
        Scaffold(
            modifier = Modifier.fillMaxSize().imePadding(),
            bottomBar = {
                if (!dictationPracticing && (state.screen in setOf(Screen.LIBRARY, Screen.HISTORY, Screen.VOCABULARY, Screen.SETTINGS) ||
                    (state.screen == Screen.MISTAKES && mistakeState?.screen == MistakeScreen.LIST))) {
                    NavigationBar(containerColor = MaterialTheme.colorScheme.surface) {
                        (listOf(Screen.LIBRARY to "题库", Screen.HISTORY to "记录") +
                            (if (mistakes != null) listOf(Screen.MISTAKES to "错题") else emptyList()) +
                            (if (vocabulary != null) listOf(Screen.VOCABULARY to "词汇") else emptyList()) + (Screen.SETTINGS to "设置")).forEach { (screen, label) ->
                            NavigationBarItem(selected = state.screen == screen, onClick = {
                                if (state.screen == Screen.MISTAKES && mistakes != null) mistakes.leave { model.navigate(screen) }
                                else if (state.screen == Screen.VOCABULARY && dictation != null) dictation.leave { model.navigate(screen) }
                                else model.navigate(screen)
                            }, enabled = !state.busy && !backupState.busy && !restoreState.busy && mistakeState?.busy != true && dictationState?.busy != true,
                                icon = { NavDrawing(screen) }, label = { Text(label) },
                                modifier = Modifier.testTag("nav-${screen.name}"))
                        }
                    }
                }
            },
        ) { padding ->
            Box(Modifier.fillMaxSize().padding(padding)) {
                when {
                    state.loading || restoreState.phase == RestorePhase.INITIALIZING -> Column(Modifier.align(Alignment.Center), horizontalAlignment = Alignment.CenterHorizontally) {
                        CircularProgressIndicator(); Spacer(Modifier.height(16.dp)); Text("正在准备离线题库…")
                    }
                    state.assets.isEmpty() -> Column(Modifier.align(Alignment.Center), horizontalAlignment = Alignment.CenterHorizontally) {
                        Text("题库暂时无法读取"); Button(onClick = { model.reload() }) { Text("重试") }
                    }
                    else -> when (state.screen) {
                        Screen.LIBRARY -> LibraryScreen(state, model)
                        Screen.PRACTICE -> state.session?.let { PracticeScreen(state, model, annotations) }
                        Screen.HISTORY -> pages.SaveableStateProvider("records") {
                            if (statistics == null) HistoryScreen(state, model) else RecordsScreen(state, model, statistics)
                        }
                        Screen.REVIEW -> state.review?.let { ReviewScreen(it, model, annotations, state.setReview, showPracticeHistory) }
                        Screen.MISTAKES -> if (mistakes != null && mistakeState != null) MistakeScreenContent(mistakeState, mistakes, annotations)
                        Screen.VOCABULARY -> if (vocabulary != null) VocabularyScreen(vocabulary, dictation)
                        Screen.SETTINGS -> SettingsScreen(state, model, backups, restores)
                    }
                }
                if (state.busy && state.screen != Screen.PRACTICE) LinearProgressIndicator(Modifier.fillMaxWidth())
                if (vocabularyState?.timingError != null && state.screen != Screen.VOCABULARY &&
                    !vocabularyState.lookupOpen && vocabularyState.detail == null && vocabularyState.editor == null) {
                    Card(Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(16.dp)) {
                        Column(Modifier.padding(16.dp)) {
                            Text(vocabularyState.timingError, color = MaterialTheme.colorScheme.error, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
                            TextButton(onClick = { vocabulary?.retryTiming() }) { Text("重试保存浏览时长") }
                        }
                    }
                }
            }
        }
        AnnotationDialogs(annotations)
        vocabulary?.let { VocabularyDialogs(it) }
        if (restoreState.interrupted) AlertDialog(onDismissRequest = restores::acknowledgeInterruption,
            title = { Text("上次恢复结果") }, text = { Text(restoreState.message.orEmpty()) },
            confirmButton = { TextButton(onClick = { restores.acknowledgeInterruption(); model.navigate(Screen.SETTINGS) }) { Text("前往备份设置") } })
        if (backupState.interrupted) AlertDialog(onDismissRequest = backups::acknowledgeInterruption,
            title = { Text("备份导出已中断") }, text = { Text(backupState.message.orEmpty()) },
            confirmButton = { TextButton(onClick = { backups.acknowledgeInterruption(); model.navigate(Screen.SETTINGS) }) { Text("前往备份设置") } })
        state.error?.let { error ->
            AlertDialog(onDismissRequest = model::dismissError, title = { Text("暂时无法完成") }, text = { Text(error) },
                confirmButton = { TextButton(onClick = model::dismissError) { Text("知道了") } })
        }
      }
    }
}
