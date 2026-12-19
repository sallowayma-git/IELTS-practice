import assert from 'node:assert/strict'
import { createRequire } from 'node:module'
import { fileURLToPath } from 'node:url'
import * as runtime from '../../../apps/writing-vue/src/api/history-repository.js'

// Compare the actual ESM namespace and aggregate to the declarations that a
// real TS consumer resolves, including missing or fabricated named exports.
const app = new URL('../../../apps/writing-vue/', import.meta.url)
const ts = createRequire(new URL('package.json', app))('typescript')
const fixture = fileURLToPath(new URL('./historyRepository.contract.ts', import.meta.url))
const program = ts.createProgram([fixture], {
  strict: true, noEmit: true, skipLibCheck: true, types: [],
  target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext,
  moduleResolution: ts.ModuleResolutionKind.Bundler,
  baseUrl: fileURLToPath(app), paths: { '@/*': ['src/*'] }
})
assert.deepEqual(ts.getPreEmitDiagnostics(program).map(d => ts.flattenDiagnosticMessageText(d.messageText, '\n')), [])
const checker = program.getTypeChecker()
const source = program.getSourceFile(fileURLToPath(new URL('src/api/history-repository.d.ts', app)))
const symbols = checker.getExportsOfModule(checker.getSymbolAtLocation(source))
const names = symbols.filter(s => s.flags & (ts.SymbolFlags.Value | ts.SymbolFlags.Alias)).map(s => s.name)
assert.deepEqual(Object.keys(runtime).sort(), names.sort())
const aggregate = symbols.find(s => s.name === 'historyRepository')
const fields = checker.getTypeAtLocation(aggregate.valueDeclaration).getProperties().map(s => s.name)
assert.deepEqual(Object.keys(runtime.default).sort(), fields.sort())
assert.equal(runtime.default, runtime.historyRepository)
for (const key of fields) assert.equal(runtime.default[key], runtime[key])
assert.equal(runtime.isTauriRuntime(), false)
const submission = runtime.mapHistoryDetailToSubmission({
  attempt: { id: 'a', activity: 'reading', correctCount: 3, questionCount: 4, scoreValue: 0.75 }
})
assert.equal(submission.attemptId, 'a')
assert.deepEqual(submission.scoreInfo, { correct: 3, totalQuestions: 4, percentage: 75 })
await assert.rejects(runtime.clearHistory('writing', 1), { code: 'history.scope_changed' })

// Exercise the actual repository through a read-only Tauri bridge. No native
// command, database or filesystem is consulted by these scenarios.
let respond
const invoke = async (command, args) => ({ ok: true, data: respond(command, args) })
globalThis.window = { __TAURI_INTERNALS__: { invoke }, __TAURI__: { core: { invoke } } }
try {
  const query = {
    activity: 'writing', search: 'Essay', taskType: 'task1', scoreScale: 'band9',
    startDate: '2026-01-01', endDate: '2026-12-31', minScore: 5.5, maxScore: 8
  }
  const total = 50_001
  const page = ({ limit, offset }) => ({
    total, limit, offset, snapshotVersion: 'v1',
    items: Array.from({ length: Math.min(limit, total - offset) }, (_, i) => ({
      id: String(total - offset - i), activity: 'writing', scoreEstimate: true
    }))
  })
  const requests = []
  respond = (command, args) => {
    requests.push({ command, ...args })
    return page(args.query)
  }
  const all = await runtime.listHistoryAll(query)
  assert.equal(all.total, total)
  assert.equal(all.items.length, total)
  assert.equal(all.truncated, false)
  assert.equal(all.nextCursor, null)
  assert.equal(all.items[0].id, '50001')
  assert.equal(all.items.at(-1).id, '1')
  assert.equal(all.items.at(-1).scoreEstimate, true)
  assert.equal(requests.length, 251)
  assert.deepEqual(requests.at(-1), { command: 'list_history', query: { ...query, limit: 200, offset: 50000 } })
  const partial = await runtime.listHistoryAll(query, { maxItems: 203 })
  assert.equal(partial.items.length, 203)
  assert.equal(partial.total, total)
  assert.equal(partial.nextCursor, '203')
  assert.equal(partial.truncated, true)

  for (const changed of [
    { snapshotVersion: 'v2' }, { total: total + 1 }, { offset: 0 }, { items: [] },
    { items: [{ id: String(total), activity: 'writing' }] }
  ]) {
    respond = (_, { query }) => ({ ...page(query), ...(query.offset ? changed : {}) })
    await assert.rejects(runtime.listHistoryAll(query), { code: 'history.export_changed' })
  }
  respond = (_, { query }) => ({ ...page(query), snapshotVersion: undefined })
  await assert.rejects(runtime.listHistoryAll(query), {
    code: 'history.export_unverified', recordCount: 200, total
  })
  respond = () => ({ items: [{ id: 'old' }], total: 1, offset: 0, limit: 200 })
  assert.equal((await runtime.listHistoryAll(query)).items[0].id, 'old')

  let request
  const report = { format: 'csv', body: 'id\n1\n', total: 1, recordCount: 1, truncated: false }
  respond = (command, args) => { request = { command, ...args }; return report }
  const csv = await runtime.exportHistory('csv', { ...query, limit: 1, offset: 8 })
  assert.deepEqual(request, { command: 'export_history', persist: true, cmd: { format: 'csv', query } })
  assert.deepEqual(csv.result, report)
  respond = (_, args) => { request = args; return { ...report, format: 'json', body: '[{"id":"1"}]' } }
  await runtime.exportHistory('json', query, { persist: false })
  assert.deepEqual(request, { persist: false, cmd: { format: 'json', query } })
  for (const changed of [{ total: 2 }, { truncated: true }, { body: '' }]) {
    respond = () => ({ ...report, ...changed })
    await assert.rejects(runtime.exportHistory('csv'), { code: 'history.export_incomplete' })
  }
  respond = () => ({ body: 'id\n1\n', recordCount: 1, format: 'csv' })
  await assert.rejects(runtime.exportHistory('csv'), { code: 'history.export_unverified', recordCount: 1 })
} finally {
  delete globalThis.window
}
