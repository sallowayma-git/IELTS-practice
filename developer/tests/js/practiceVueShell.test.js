#!/usr/bin/env node
/**
 * Shipping shell contract: this test intentionally targets only the Tauri 2
 * host and the Vue frontend.  Electron/Fastify were retired and must not be
 * smuggled back into a product test as a second source of truth.
 */
import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { featureFlags, resolveFeatureFlag } from '../../../apps/writing-vue/src/config/feature-flags.js'
import { t, applyUiLocale } from '../../../apps/writing-vue/src/i18n/index.js'
import { NAV_ITEMS } from '../../../apps/writing-vue/src/config/nav-items.js'
import { unwrapCommandResponse } from '../../../apps/writing-vue/src/api/tauri-bridge.js'

const here = path.dirname(fileURLToPath(import.meta.url))
const root = path.resolve(here, '..', '..', '..')

function read(relativePath) {
  return fs.readFileSync(path.join(root, relativePath), 'utf8').replace(/\r\n/g, '\n')
}

function has(source, snippet, label) {
  assert.ok(source.includes(snippet), `${label} missing: ${snippet}`)
}

function lacks(source, snippet, label) {
  assert.ok(!source.includes(snippet), `${label} must not contain: ${snippet}`)
}

function bilingual(key, zh, en, values) {
  assert.equal(t(key, values), zh)
  try {
    applyUiLocale('en-US')
    assert.equal(t(key, values), en)
  } finally {
    applyUiLocale('zh-CN')
  }
}

function testVueRoutesAndShell() {
  const routes = read('apps/writing-vue/src/main.js')
  const app = read('apps/writing-vue/src/App.vue')
  // Catalog strings moved to config/nav-items.js; the template stays in NavBar.vue.
  const nav = `${read('apps/writing-vue/src/components/NavBar.vue')}
${read('apps/writing-vue/src/config/nav-items.js')}`
  const flags = read('apps/writing-vue/src/config/feature-flags.js')

  for (const route of [
    "path: '/library'",
    "path: '/reading/:assetId'",
    "path: '/reading-suite/:sessionId'",
    "path: '/reading/:assetId/review/:sessionId'",
    "path: '/writing'",
    "path: '/notebook'"
  ]) has(routes, route, 'Vue practice route')
  has(routes, "redirect: { name: 'Notebook' }", 'retired memory center lands on the notebook')

  has(app, 'showShellNav', 'shared App shell nav gate')
  has(app, 'framelessRouteNames', 'immersive-only shell escape hatch')
  lacks(app, "'PracticeLibrary'", 'Library must remain inside the shared App shell')
  has(nav, '<router-link to="/" class="brand-block">', 'product brand route')
  const browse = NAV_ITEMS.find(item => item.key === 'browse')
  const primary = ['overview', 'coach', 'browse', 'vocabulary', 'notebook', 'history', 'more', 'settings']
    .map(key => NAV_ITEMS.find(item => item.key === key))
  const entries = [...primary, ...browse.sub]
  assert.deepEqual(entries.map(item => item.label), ['总览', 'Nina', '题库', '生词', '札记', '历史', '更多', '设置', '阅读', '写作', '听力'])
  try {
    applyUiLocale('en-US')
    assert.deepEqual(entries.map(item => item.label), ['Overview', 'Nina', 'Question bank', 'Vocabulary', 'Notebook', 'History', 'More', 'Settings', 'Reading', 'Writing', 'Listening'])
    assert.equal(t('shell.sections', { name: browse.label }), 'Question bank sections')
  } finally {
    applyUiLocale('zh-CN')
  }
  assert.equal(t('shell.sections', { name: browse.label }), '题库分类')
  // 题库 owns a secondary row (阅读 / 写作); 写作 no longer claims /topics.
  assert.deepEqual(browse.sub[0].match, ['/'])
  assert.equal(browse.sub[0].view, 'browse')
  assert.equal(browse.sub[1].to, '/topics')
  assert.deepEqual(browse.sub[1].match, ['/topics', '/writing', '/evaluating/', '/result/'])
  has(nav, "key: 'listening', to: '/listening'", 'listening sub-entry under 题库')
  lacks(nav, "key: 'writing', to: '/writing'", 'duplicate primary writing tab')
  has(nav, "t('shell.sections', { name: activeEntry.label })", 'sub-row landmark')
  lacks(nav, "'/result/', '/topics'", 'top-level writing must not match /topics')
  lacks(nav, "label: '智能体'", 'agent workbench is not a learner nav entry')
  lacks(routes, 'AgentConsole', 'the retired Agent console has no route')
  has(routes, "path: '/agent'", 'old /agent links still resolve')
  has(app, "'atlas-exam'", 'exam routes keep their frozen theme root')
  lacks(flags, 'agentWorkspaceV1', 'the retired Agent console flag is gone')
  has(flags, 'VITE_FEATURE_READING_ATTEMPT_REVIEW_V1', 'Attempt Review build-time rollback flag')
  const readingPage = read('apps/writing-vue/src/views/PracticeReadingPage.vue')
  const readingReview = read('apps/writing-vue/src/modules/practice-reading/components/ReadingReviewPanel.vue')
  const learningRepository = read('apps/writing-vue/src/api/learning-repository.js')
  has(readingPage, ':attempt-review-enabled="featureFlags.readingAttemptReviewV1 && !embeddedSuiteReview && !lanHides(\'agent-review\')"', 'Attempt Review UI flag gate')
  has(readingReview, 'v-if="attemptReviewEnabled"', 'Attempt Review panel flag gate')
  for (const command of ['learning_compare_attempts', 'agent_run_attempt_review', 'agent_get_run']) {
    has(learningRepository, command, 'Attempt Review Tauri repository command')
  }
  assert.equal(resolveFeatureFlag(undefined, true), true, 'unset flags keep their default')
  assert.equal(resolveFeatureFlag('false', true), false, 'explicit false disables a flag')
  assert.equal(resolveFeatureFlag('TRUE', false), true, 'feature flag parsing is case-insensitive')
}

function testLibraryHasOneProductShell() {
  const library = read('apps/writing-vue/src/views/PracticeLibraryPage.vue')
  const readingBrowse = read('apps/writing-vue/src/modules/practice-reading/components/ReadingBrowsePanel.vue')
  const librarySettings = read('apps/writing-vue/src/modules/practice-reading/useReadingDataTools.js')
  const navBar = read('apps/writing-vue/src/config/nav-items.js')
  const client = read('apps/writing-vue/src/api/client.js')
  const skin = read('apps/writing-vue/src/styles/opensource-skin.css')

  has(library, 'data-practice-reading-home data-library-ready', 'stable Library ready marker')
  has(library, '<h1 class="library-workspace-header__title">{{ headerTitle }}</h1>', 'local workspace title is per view')
  has(library, 'v-if="activeView !== \'browse\'" class="library-chrome"', 'browse owns its own single page heading')
  assert.match(readingBrowse, /<LibrarySearchCard[\s\S]*<h1 id="browse-title">[^<]*reading\.reading-library/, 'browse header is the reading library')
  assert.match(library, /headerTitle = computed\([^\n]*reading\.overview[^\n]*reading\.more-tools/, 'more header covers tools across activities')
  bilingual('reading.library-reading', '题库 · 阅读', 'Library · Reading')
  bilingual('listening.listening', '题库 · 听力', 'Library · Listening')
  assert.match(readingBrowse, /page-header-kicker">[^<]*reading\.library-reading/, 'reading library kicker')
  bilingual('reading.reading-library', '阅读题库', 'Reading library')
  bilingual('reading.more-tools', '更多工具', 'More tools')
  lacks(library, 'library-view-tabs', 'Library views are top-nav entries, not an in-page tab strip')
  for (const view of ['browse', 'more']) has(navBar, `libraryView('${view}')`, `top nav entry for Library ${view}`)
  lacks(library, 'hero-brand-text', 'duplicate Library product brand')
  lacks(library, 'main-nav hero-nav', 'duplicate Library product navigation')
  lacks(library, 'practice-library-legacy', 'legacy Library shell ownership')
  lacks(library, 'practice-library-open-source', 'doubled Library skin ownership')
  assert.ok(!/^\.view\b/m.test(library), 'Library stylesheet leaks a naked .view selector')
  assert.ok(!/^\.btn\b/m.test(library), 'Library stylesheet leaks a naked .btn selector')
  has(skin, '.atlas-paper {', 'paper skin is scoped to non-exam routes')
  lacks(skin, '.atlas-source-ui .practice-library', 'Library owns its layout in PracticeLibraryPage.vue')
  assert.ok(/^\.atlas-paper \[data-practice-reading-home\] \.library-body \{/m.test(library), 'Library styles are rooted at the home root')
  for (const retired of [
    'clearPracticeCache',
    'clear-practice-cache',
    'practice_reading_answers_',
    'practice_reading_submission_'
  ]) {
    lacks(`${library}\n${librarySettings}`, retired, 'retired browser-owned Reading cache')
  }
  for (const retired of [
    'notImplemented(',
    'uploadImage()',
    'deleteImage()',
    'getImagePath()',
    'requestEventStream()'
  ]) {
    lacks(client, retired, 'dead Tauri API facade')
  }
}

function testWritingTopicCards() {
  const topics = read('apps/writing-vue/src/views/TopicManagePage.vue')

  assert.match(topics, /<p class="page-header-kicker">[^<]*writing\.question-bank-writing/, 'writing library kicker')
  assert.match(topics, /<h1>[^<]*writing\.writing-question-bank/, 'writing library title')
  bilingual('writing.question-bank-writing', '题库 · 写作', 'Library · Writing')
  bilingual('writing.writing-question-bank', '写作题库', 'Writing question bank')
  has(topics, 'repeat(auto-fill, minmax(min(300px, 100%), 1fr))', 'practice card grid')
  has(topics, '<LibrarySearchCard :search-label=', 'writing uses the shared search card')
  assert.match(topics, /#search[\s\S]*<LibraryToolbar[\s\S]*data-tour="library-topic-actions"/, 'filters and actions follow the search')
  has(topics, 'id="topic-search"', 'search keeps its id')
  assert.match(topics, /segmented: true[\s\S]{0,120}id: 'topic-filter-type'/, 'type filter is a segmented control')
  has(topics, "id: 'topic-filter-category'", 'category filter keeps its id')
  has(topics, "id: 'topic-filter-difficulty'", 'difficulty filter keeps its id')
  testLibraryToolbarOrder()
  lacks(topics, 'has-rail', 'topics page has no filter rail layout')
  lacks(topics, 'topic-rail', 'topics page has no rail markup or CSS')
  has(topics, "router.push({ name: 'Compose', query: { topicId: topic.id, taskType: topic.type } })", 'practice entry hands topic to Compose')
  assert.match(topics, /:aria-label="[^"]*writing\.difficulty-5[^>]*topic.difficulty/, 'difficulty dots are labelled')
  bilingual('writing.difficulty-5', '难度 3/5', 'Difficulty 3/5', { p0: 3 })
  lacks(topics, 'list-row', 'topic cards are not list rows')
  const topicGrid = topics.slice(topics.indexOf('<div class="topic-grid">'), topics.indexOf('</section>'))
  assert.ok(topicGrid.includes('topic-card__actions'), 'the card grid was located')
  lacks(topicGrid, '<router-link', 'topic cards are not links')
  assert.deepEqual(topics.match(/<router-link[^>]*>/g), ['<router-link class="btn btn-link" :to="{ name: \'WritingSimulationLibrary\' }">'],
    'the only link on the page is the set dialog entry to simulation records')
  has(topics, 'class="btn btn-ghost btn-sm edit"', 'edit action keeps its hook')
  has(topics, 'class="btn btn-danger-ghost btn-sm delete"', 'delete action keeps its hook')
}

function testLibraryToolbarOrder() {
  const toolbar = read('apps/writing-vue/src/components/library/LibraryToolbar.vue')
  has(toolbar, "const FIELD_ORDER = ['source', 'part', 'category', 'difficulty', 'frequency', 'progress']", 'one filter order')
  assert.match(toolbar, /favorite && \{ key: 'favorite'[\s\S]*hotlist && \{ key: 'hotlist'/, 'favourites precede trending')
  assert.match(toolbar, /class="library-toolbar__tools"[\s\S]*library-toolbar__count[\s\S]*name="sort"[\s\S]*name="options"[\s\S]*data-tour="library-suite"[\s\S]*name="actions"/, 'count, sort, build a set, page actions')
  for (const view of ['ListeningLibraryPage', 'TopicManagePage']) {
    has(read(`apps/writing-vue/src/views/${view}.vue`), '<LibraryToolbar', `${view} uses the shared toolbar`)
  }
  has(read('apps/writing-vue/src/modules/practice-reading/components/ReadingBrowsePanel.vue'), '<LibraryToolbar', 'reading uses the shared toolbar')
}

function testReadingActionOwnership() {
  const page = read('apps/writing-vue/src/views/PracticeReadingPage.vue')
  const skin = read('apps/writing-vue/src/modules/reading-unified/styles/unified.css')
  const hostExtras = read('apps/writing-vue/src/modules/practice-reading/styles/host-extras.css')
  const designSystem = read('apps/writing-vue/src/styles/design-system/index.css')
  const nav = read('apps/writing-vue/src/modules/reading-unified/components/UnifiedPracticeNav.vue')
  const interactions = read('apps/writing-vue/src/modules/practice-reading/useReadingInteractions.ts')
  const preferences = read('apps/writing-vue/src/modules/practice-reading/useReadingUiPreferences.ts')
  const preferenceStore = read('apps/writing-vue/src/composables/useTauriPreferences.js')

  has(nav, 'id="exit-btn"', 'stable Reading exit identifier')
  has(nav, 'id="submit-btn"', 'stable Reading submit identifier')
  has(nav, "$emit('leave')", 'Reading exit event')
  has(page, '@leave="handleLeave"', 'page-owned guarded leave flow')
  has(page, "{ name: 'PracticeReadingSuite', params: { sessionId: activeSuiteSessionId.value } }", 'suite Exit returns to the set')
  has(page, 'scheduleDraftAutosave()', 'answer changes enqueue an automatic draft save')
  lacks(page, 'options-snapshot', 'reading options use automatic draft saves')
  has(page, 'src="../modules/reading-unified/styles/unified.css"', 'exam page wears the generated unified skin')
  has(page, 'src="../modules/practice-reading/styles/host-extras.css"', 'host-only surfaces styled separately')
  has(skin, 'GENERATED FILE', 'unified skin is generated from the opensource page')
  has(skin, 'overscroll-behavior: contain;', 'pane-local Reading scroll')
  lacks(designSystem, "./exam-theme.css", 'retired navy exam theme')
  has(hostExtras, '.runified.exam-mode #reading-coach-fab', 'exam mode hides coach chrome')
  has(designSystem, "./tokens.css", 'paper tokens registered in design system')
  has(read('apps/writing-vue/src/styles/main.css'), "./design-system/exam-frozen.css", 'exam freeze layer loaded before the paper skin')
  has(read('apps/writing-vue/src/styles/design-system/exam-frozen.css'), '.atlas-exam {', 'exam token pin')
  has(interactions, 'readOnlyModeSource', 'single read-only interaction source')
  lacks(interactions, 'reviewModeSource', 'split review-only interaction source')
  has(page, 'ref="settingsPanel"', 'Reading settings dialog element ref')
  has(page, '@keydown="handleSettingsDialogKeydown"', 'Reading settings Escape/focus handling')
  has(read('apps/writing-vue/src/modules/reading-unified/components/UnifiedExamHeader.vue'), 'aria-controls="settings-panel"', 'Reading settings trigger relationship')
  has(preferences, 'function handleSettingsDialogKeydown', 'Reading settings keyboard controller')
  has(preferences, 'function focusFirstPanelControl', 'Reading settings initial focus')
  has(preferenceStore, 'async function setDurable', 'awaitable SQLite preference write')
  has(preferenceStore, 'async function hydrateStrict', 'fail-closed preference hydration')
  has(page, 'await initializeDisplayPreferences()', 'reading initializes the shared display preferences')
  has(read('apps/writing-vue/src/modules/reading-unified/composables/useUnifiedDisplay.js'),
    'await preferences.hydrateStrict()', 'reading display preferences hydrate fail-closed')
  lacks(preferences, 'suite_auto_advance_after_submit', 'the suite flow owns passage transitions')
  lacks(preferences, 'localStorage', 'reading preferences live only in SQLite')
  has(page, "return t('listening.submit-answers')", 'Reading uses the saved submit label')
  bilingual('listening.submit-answers', '提交作答', 'Submit answers')
  has(page, '<h3 class="settings-title">AI 教练</h3>', 'existing Reading coach settings heading')
}

function testTauriCommandBoundary() {
  const tauri = read('src-tauri/src/lib.rs')
  const ai = read('src-tauri/src/commands/ai.rs')
  const writing = read('src-tauri/src/commands/writing.rs')
  const settings = read('apps/writing-vue/src/api/settings-repository.js')

  for (const command of [
    'commands::ai::ai_list_configs',
    'commands::ai::ai_test_provider',
    'commands::writing::writing_start_evaluation',
    'commands::writing::writing_submit_attempt'
  ]) has(tauri, command, 'registered Tauri command')
  has(ai, 'config_id: String', 'selected AI config test command parameter')
  has(ai, 'load_runtime_for_config', 'selected AI config runtime loader')
  has(writing, 'load_provider_config(&db, &vault)', 'vault-aware writing preflight')
  has(settings, "invokeData('ai_test_provider', { configId })", 'Vue selected-config test command')
}

function testSettingsNativeBackupOwnership() {
  const dir = 'apps/writing-vue/src/modules/settings/'
  const page = read('apps/writing-vue/src/views/SettingsPage.vue')
  const dataCard = read(dir + 'DataCard.vue')
  const transfer = read(dir + 'useDataTransfer.js')
  const appearance = read('apps/writing-vue/src/composables/appearance.js')
  const timeMachine = read(dir + 'TimeMachineDialog.vue')
  const library = read(dir + 'LibraryDataDialog.vue')
  const about = read(dir + 'AboutCard.vue')
  const settings = [page, dataCard, transfer, timeMachine, library, about].join('\n')

  // Export, import and restore points are native operations behind one data card.
  for (const operation of [
    'exportData',
    'importFromFile',
    'restoreToPoint',
    'refreshPoints',
    'createBackup(',
    'listBackups(',
    'pickBackupImportPath(',
    'importBackupPath(',
    'restoreAppearancePreferences('
  ]) has(transfer, operation, 'native Settings data-transfer operation')
  has(appearance, 'reloadTauriPreferences()', 'restoring data refreshes the durable preferences')
  for (const part of ['transfer.exportData', 'transfer.importFromFile', 'TimeMachineDialog', 'LibraryDataDialog', 'id="settings-reading"']) {
    has(dataCard, part, 'one action per data row')
  }
  has(timeMachine, "t('settings.restore-to-this-point')", 'time machine restores through the shared preview')
  bilingual('settings.restore-to-this-point', '恢复到此时间点', 'Restore to this point')
  assert.ok(!timeMachine.includes('latestAuto'), 'automatic saves are restore points, not a separate panel')
  bilingual('settings.automatically-saved', '自动保存', 'Automatically saved')

  const general = read(dir + 'GeneralCard.vue')
  has(about, 'class="about-identity__name">{{ APP_NAME }}', 'shared product name in About')
  has(about, "t('settings.version') }} {{ appVersion }}", 'app version in About')
  for (const control of ['check-updates-btn', 'ota-auto-check']) {
    has(about, `id="${control}"`, 'update control lives in About')
    assert.ok(!general.includes(`id="${control}"`), `General repeats ${control}`)
  }
  has(about, 'https://github.com/sallowayma-git/IELTS-practice', 'GitHub points to the project')
  // Library data (reading, writing, clear-history) lives in its own dialog, split by domain.
  for (const dialogPart of ['CLEAR_SCOPES', "confirmClearHistory(scope.key)", 'ZyzReadingImport', 'openWritingTopicLibrary']) {
    has(library, dialogPart, 'library data dialog contract')
  }
  for (const retired of [
    'ielts_writing_settings_backups_v1',
    'settingsSnapshotListOpen',
    'settingsBackupListOpen',
    'settingsBackups',
    "openSettingsDetail('data')",
    "activeTab === 'data'",
    '清空所有历史',
    'backup-list-btn',
    'exportSettingsData',
    'handleSettingsImport',
    'clear-cache-btn',
    'force-refresh-btn',
    'herbal_green_flat_logo',
    'Phase 05',
    // Export is never called a backup; the old dual entry points are gone.
    'createFullAppBackup',
    'restoreFullAppBackup',
    'showNativeBackupList',
    '备份全部数据',
    '从备份恢复',
    '立即备份',
    'dataDialogTab'
  ]) lacks(settings, retired, 'retired Settings mirror, dead action or duplicate data entry')
}

function testSettingsPromptManagementContract() {
  const dir = 'apps/writing-vue/src/modules/settings/'
  const ai = read(dir + 'AiCard.vue')
  const manager = read(dir + 'PromptManagerDialog.vue')
  const editor = read(dir + 'PromptEditorDialog.vue')
  const repository = read('apps/writing-vue/src/api/prompt-profiles-repository.js')

  has(ai, "t('settings.custom-instructions')", 'AI card exposes custom prompts')
  bilingual('settings.custom-instructions', '自定义提示词', 'Custom instructions')
  for (const command of [
    'prompt_points_list', 'prompt_profiles_state', 'prompt_profile_item_get', 'prompt_profile_item_save',
    'prompt_profile_create', 'prompt_profile_activate', 'prompt_profile_rename', 'prompt_profile_delete'
  ]) has(repository, `'${command}'`, 'prompt profile Tauri command')
  has(manager, "t('settings.changes-go-into-the-active-snapshot-if')", 'snapshot hint')
  assert.match(t('settings.changes-go-into-the-active-snapshot-if'), /^修改任意提示词会保存到当前快照/)
  has(manager, 'PromptEditorDialog', 'one reusable editor')
  has(editor, 'point.maxChars', 'editor enforces the per-point body limit')
  for (const retired of ['importPromptConfig', 'exportPromptConfig', 'writing_prompt_', 'prompts.listAll']) {
    lacks(ai + manager + editor + repository, retired, 'retired prompt version management')
  }
}

function testNoRetiredHostBoundary() {
  const shipping = [
    read('apps/writing-vue/src/main.js'),
    read('apps/writing-vue/src/App.vue'),
    read('apps/writing-vue/src/api/tauri-bridge.js'),
    read('src-tauri/src/lib.rs'),
    read('src-tauri/Cargo.toml')
  ].join('\n')
  for (const retired of ['electronAPI', 'window.electron', 'ipcRenderer']) {
    lacks(shipping, retired, 'retired host boundary')
  }
  assert.ok(!/from\s*['"]fastify['"]/.test(shipping), 'shipping code imports Fastify')
  assert.ok(!/\bfastify\s*=/.test(read('src-tauri/Cargo.toml')), 'Tauri host declares Fastify')
}

function testCommandErrorEnvelope() {
  let thrown
  try {
    unwrapCommandResponse({
      ok: false,
      error: {
        code: 'agent.provider_failed',
        message: 'provider failed',
        retryable: true,
        context: { runId: 'run-failed' },
        causeId: 'cause-failed'
      }
    }, 'agent_run')
  } catch (error) {
    thrown = error
  }
  assert.equal(thrown?.code, 'agent.provider_failed')
  assert.equal(thrown?.retryable, true)
  assert.deepEqual(thrown?.context, { runId: 'run-failed' })
  assert.equal(thrown?.causeId, 'cause-failed')
}

function testDashboardReadsDayAggregate() {
  const dashboard = read('apps/writing-vue/src/modules/dashboard/useDashboard.js')
  // Streak and this-week counts span the whole history, so they come from the
  // per-day aggregate, never from paging records.
  has(dashboard, 'listHistoryActivityDays()', 'dashboard reads the whole-history day aggregate')
  lacks(dashboard, 'listHistoryAll', 'dashboard must not page every record')
  lacks(dashboard, 'LOAD_LIMIT', 'dashboard has no single-page record cap')
}

testVueRoutesAndShell()
testLibraryHasOneProductShell()
testWritingTopicCards()
testReadingActionOwnership()
testTauriCommandBoundary()
testSettingsNativeBackupOwnership()
testSettingsPromptManagementContract()
testNoRetiredHostBoundary()
testCommandErrorEnvelope()
testDashboardReadsDayAggregate()
console.log('Tauri Vue shell contract: ok')
