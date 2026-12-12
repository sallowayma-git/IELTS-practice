#!/usr/bin/env node
import assert from 'node:assert'
import fs from 'node:fs'
import path from 'node:path'
import vm from 'node:vm'
import { fileURLToPath } from 'node:url'
import { applyUiLocale, t } from '../../../apps/writing-vue/src/i18n/index.js'

const __filename = fileURLToPath(import.meta.url)
const __dirname = path.dirname(__filename)
const repoRoot = path.resolve(__dirname, '..', '..', '..')

function loadModule(relativePath, injected = {}) {
  const absolutePath = path.join(repoRoot, relativePath)
  const originalSource = fs.readFileSync(absolutePath, 'utf8')
  const exportNames = Array.from(originalSource.matchAll(/export function\s+([A-Za-z0-9_]+)/g)).map((match) => match[1])
  let source = originalSource

  source = source
    .replace(/import\s+\{([^}]+)\}\s+from\s+'(?:\.\.\/)+i18n\/index\.js'/g, 'const {$1} = __deps.i18n')
    .replace(/import\s+\{([^}]+)\}\s+from\s+'vue'/g, 'const {$1} = __deps.vue')
    .replace(/import\s+\{([^}]+)\}\s+from\s+'\.\/api'/g, 'const {$1} = __deps.api')
    .replace(/import\s+\{([^}]+)\}\s+from\s+'\.\/contracts'/g, 'const {$1} = __deps.contracts')
    .replace(/import\s+\{([^}]+)\}\s+from\s+'\.\/readingLibraryCore\.js'/g, 'const {$1} = __deps.readingLibraryCore')
    .replace(/import\s+\{([^}]+)\}\s+from\s+'\.\/readingAssetCore\.js'/g, 'const {$1} = __deps.readingAssetCore')
    .replace(/import\s+\{([^}]+)\}\s+from\s+'\.\/readingHistoryCore\.js'/g, 'const {$1} = __deps.readingHistoryCore')
    .replace(/^interface\s+\w+\s*\{[^\r\n]*\}\s*$/gm, '')
    .replace(/^interface\s+\w+\s*\{[\s\S]*?^\}\s*$/gm, '')
    .replace(/\bref<[^>]+>\(/g, 'ref(')
    .replace(/dependencies\s*:\s*(?:ReadingLibraryDependencies|ReadingHistoryDependencies|ReadingAssetDependencies)/g, 'dependencies')
    .replace(/assetId\s*:\s*string/g, 'assetId')
    .replace(/options\s*:\s*\{\s*fingerprint\?:\s*string,\s*afterLoad\?:\s*\(asset\s*:\s*ReadingAsset\)\s*=>\s*Promise<void>\s*\|\s*void\s*\}/g, 'options')
    .replace(/export function /g, 'function ')
    .concat('\nmodule.exports = { ')
  source += exportNames.join(', ') + ' }\n'

  const context = {
    module: { exports: {} },
    exports: {},
    __deps: {
      vue: {
        ref: (value) => ({ value }),
        computed: (getter) => ({ get value() { return getter() } })
      },
      i18n: { t },
      api: {},
      contracts: {},
      readingLibraryCore: {},
      readingAssetCore: {},
      readingHistoryCore: {},
      ...injected
    }
  }
  vm.runInNewContext(source, context, { filename: absolutePath })
  return context.module.exports
}

function toPlain(value) {
  return JSON.parse(JSON.stringify(value))
}

function testUseReadingLibraryLoadsAssets() {
  const calls = []
  const expected = { data: [{ id: 'p1-high-01' }] }
  const readingLibraryCore = loadModule('apps/writing-vue/src/modules/practice-reading/readingLibraryCore.js')
  const { useReadingLibrary } = loadModule('apps/writing-vue/src/modules/practice-reading/useReadingLibrary.ts', {
    readingLibraryCore,
    api: {
      readingLibraryApi: {
        listAssets: async () => {
          calls.push('default')
          return expected
        },
        getAsset: async () => null
      }
    }
  })

  return useReadingLibrary({ api: {
    listAssets: async () => {
      calls.push('injected')
      return expected
    },
    getAsset: async () => null
  } }).loadReadingAssets().then((result) => {
    assert.strictEqual(result, expected)
    assert.deepStrictEqual(calls, ['injected'])
  })
}

function testUseReadingHistoryExposesArchiveBackupOnly() {
  const readingHistoryCore = loadModule('apps/writing-vue/src/modules/practice-reading/readingHistoryCore.js')
  const { useReadingHistoryWithDependencies } = loadModule('apps/writing-vue/src/modules/practice-reading/useReadingHistory.ts', {
    readingHistoryCore
  })
  const calls = []
  const history = useReadingHistoryWithDependencies({
    api: {
      exportArchive: async () => { calls.push('export'); return { count: 0 } },
      importArchive: async (payload) => { calls.push(['import', payload]); return { committed: true } }
    }
  })

  // Browsing / deleting / exporting records moved to the unified history page.
  assert.deepStrictEqual(Object.keys(history).sort(), ['exportReadingHistoryArchive', 'importReadingHistoryArchive'])
  return history.exportReadingHistoryArchive()
    .then((archive) => {
      assert.deepStrictEqual(archive, { count: 0 })
      return history.importReadingHistoryArchive({ submissions: [] })
    })
    .then((result) => {
      assert.deepStrictEqual(result, { committed: true })
      assert.deepStrictEqual(calls, ['export', ['import', { submissions: [] }]])
    })
}

function testReadingBrowsePanelSearchAndFilter() {
  const { buildBrowseTitle, filterReadingAssets } = loadModule('apps/writing-vue/src/modules/practice-reading/browseFilters.js')
  const assets = [
    { id: 'p2-low-02', activity: 'reading', category: 'P2', title: 'Trees', difficulty: 'low' },
    { id: 'p1-high-01', activity: 'reading', category: 'P1', title: 'Tea History', difficulty: 'high', metadata: { dataKey: 'tea' } },
    { id: 'listen-01', activity: 'listening', category: 'P1', title: 'Audio', difficulty: 'high' }
  ]

  assert.strictEqual(buildBrowseTitle('all', 'all'), '题库浏览')
  assert.deepStrictEqual(
    filterReadingAssets(assets, {
      keyword: 'tea',
      selectedType: 'reading',
      selectedCategory: 'P1',
      frequencyFilter: 'high',
      sortMode: 'frequency-desc'
    }).map((asset) => asset.id),
    ['p1-high-01']
  )
}

async function testReadingPageLoadAssetSuccessAndFailure() {
  const readingAssetCore = loadModule('apps/writing-vue/src/modules/practice-reading/readingAssetCore.js')
  const { useReadingAsset } = loadModule('apps/writing-vue/src/modules/practice-reading/useReadingAsset.ts', {
    readingAssetCore,
    contracts: {
      normalizeReadingRecordId: (value) => String(value || '').trim()
    }
  })

  const successCalls = []
  const success = useReadingAsset({
    api: {
      getAsset: async (assetId) => {
        successCalls.push({ assetId })
        return { id: assetId, payload: { questionOrder: [] } }
      },
      listAssets: async () => ({ data: [] })
    }
  })
  const loaded = await success.loadReadingAsset('  reading-01  ', {
    afterLoad: async (asset) => successCalls.push({ afterLoad: asset.id })
  })
  assert.strictEqual(loaded.id, 'reading-01')
  assert.strictEqual(success.asset.value.id, 'reading-01')
  assert.strictEqual(success.error.value, '')
  assert.strictEqual(success.loading.value, false)
  assert.deepStrictEqual(toPlain(successCalls), [
    { assetId: 'reading-01' },
    { afterLoad: 'reading-01' }
  ])

  const failed = useReadingAsset({
    api: {
      getAsset: async () => { throw new Error('boom') },
      listAssets: async () => ({ data: [] })
    }
  })
  await assert.rejects(() => failed.loadReadingAsset('reading-02'), /boom/)
  assert.strictEqual(failed.asset.value, null)
  assert.strictEqual(failed.error.value, '阅读资源加载失败：boom')
  assert.strictEqual(failed.loading.value, false)

  const missing = useReadingAsset({
    api: {
      getAsset: async () => null,
      listAssets: async () => ({ data: [] })
    }
  })
  const result = await missing.loadReadingAsset('   ')
  assert.strictEqual(result, null)
  assert.strictEqual(missing.error.value, '缺少阅读资源编号')
}

function testReadingLibraryUsesOnlyNativeArchiveAndIndexTruth() {
  const read = (relativePath) => fs.readFileSync(path.join(repoRoot, relativePath), 'utf8')
  const page = read('apps/writing-vue/src/views/PracticeLibraryPage.vue')
  const settings = ['DataCard', 'LibraryDataDialog'].map((name) => read(`apps/writing-vue/src/modules/settings/${name}.vue`)).join('\n')
  const dataTools = read('apps/writing-vue/src/modules/practice-reading/useReadingDataTools.js')
  const moreTools = read('apps/writing-vue/src/modules/practice-reading/components/ReadingMoreToolsPanel.vue')
  const client = read('apps/writing-vue/src/api/practice-client.js')
  const repository = read('apps/writing-vue/src/api/reading-repository.js')
  const api = read('apps/writing-vue/src/modules/practice-reading/api.ts')

  for (const required of [
    'requireReadingArchiveExport',
    'requireCommittedReadingArchiveImport',
    'id="settings-reading"',
    "invokeCommand('reading_export_archive')",
    "invokeCommand('reading_import_archive'",
    "invokeCommand('reading_pick_practice_asset'"
  ]) {
    assert.ok([page, settings, dataTools, client, repository].some((source) => source.includes(required)), `native Reading boundary missing: ${required}`)
  }
  const indexCopy = 'settings.atlas-uses-a-local-rust-and-sqlite'
  assert.ok(settings.includes(`t('${indexCopy}')`), 'the native index description is visible in settings')
  assert.match(t(indexCopy), /Rust\/SQLite 本地索引/)
  try {
    applyUiLocale('en-US')
    assert.match(t(indexCopy), /local Rust and SQLite index/)
  } finally {
    applyUiLocale('zh-CN')
  }
  for (const retired of [
    'READING_BACKUP_STORAGE_KEY',
    'readReadingBackups',
    'persistReadingBackups',
    'createReadingBackup',
    'forceRefreshReadingData',
    'create-reading-backup',
    'show-reading-backup-list',
    'force-refresh-reading-data',
    'SM-2',
    'show-achievements-tool',
    'open-vocab-tool',
    'refresh: Boolean(options.refresh)',
    'Math.random() * pool.length'
  ]) {
    assert.ok(![page, settings, dataTools, moreTools, api].some((source) => source.includes(retired)), `retired Reading UI truth remains: ${retired}`)
  }
  // Old ?view=settings links must still reach the archive controls, now in 设置 → 阅读题库.
  assert.ok(page.includes("hash: '#settings-reading'"), 'Library data tools deep link must land on the settings section')
}

async function main() {
  await testUseReadingLibraryLoadsAssets()
  await testUseReadingHistoryExposesArchiveBackupOnly()
  testReadingBrowsePanelSearchAndFilter()
  await testReadingPageLoadAssetSuccessAndFailure()
  testReadingLibraryUsesOnlyNativeArchiveAndIndexTruth()
  console.log('practiceReadingCore10.test.js passed')
}

main().catch((error) => {
  console.error(error)
  process.exit(1)
})
