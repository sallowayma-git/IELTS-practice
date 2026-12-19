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
assert.equal(runtime.mapHistoryDetailToSubmission({ attempt: { id: 'a', activity: 'reading' } }).attemptId, 'a')
await assert.rejects(runtime.clearHistory('writing', 1), { code: 'history.scope_changed' })
