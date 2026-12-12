import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import fs from 'node:fs'
import { createRequire } from 'node:module'
import os from 'node:os'
import path from 'node:path'
import { after, test } from 'node:test'
import { fileURLToPath } from 'node:url'
import vm from 'node:vm'
import { t } from '../../../apps/writing-vue/src/i18n/index.js'

const root = fileURLToPath(new URL('../../../', import.meta.url))
const appRequire = createRequire(new URL('../../../apps/writing-vue/package.json', import.meta.url))
const { computed, ref } = appRequire('vue')
const ts = appRequire('typescript')
const exporter = path.join(root, 'developer/tests/tools/reading-json/export_generated_reading_dataset.node.js')
const shippingPack = path.join(root, 'assets/resource-pack/reading')
const generatedPack = fs.mkdtempSync(path.join(os.tmpdir(), 'reading-explanation-export-'))
after(() => {
  assert.equal(path.dirname(generatedPack), path.resolve(os.tmpdir()))
  fs.rmSync(generatedPack, { recursive: true, force: true })
})
execFileSync(process.execPath, [exporter, '--output-dir', generatedPack], { cwd: root })

const readJson = (filename) => JSON.parse(fs.readFileSync(filename, 'utf8'))
const manifest = readJson(path.join(generatedPack, 'manifest.json'))
const examId = 'p1-low-61'
const entry = manifest.entries.find((item) => item.examId === examId)
const shipped = readJson(path.join(shippingPack, entry.file))
const sourceContext = vm.createContext({
  __READING_EXPLANATION_DATA__: { register(id, payload) { this[id] = payload } }
})
const explanationRoot = path.join(root, 'assets/generated/reading-explanations')
const notes = readJson(path.join(path.dirname(exporter), 'evo_passage_notes.json'))
const supplements = readJson(path.join(path.dirname(exporter), 'evo_question_notes.json'))
vm.runInContext(fs.readFileSync(path.join(explanationRoot, 'manifest.js'), 'utf8'), sourceContext)

test('resource export includes registered explanations and hashes the complete payload', () => {
  assert.equal(manifest.assetCount, manifest.entries.length)
  for (const item of manifest.entries) {
    const raw = fs.readFileSync(path.join(generatedPack, item.file))
    assert.equal(createHash('sha256').update(raw).digest('hex'), item.sha256, item.examId)
    const explanationEntry = sourceContext.__READING_EXPLANATION_MANIFEST__[item.examId]
    const payload = JSON.parse(raw)
    assert.deepEqual(raw, fs.readFileSync(path.join(shippingPack, item.file)), item.examId)
    const review = payload.reviewExplanations
    const extra = supplements[item.examId]
    const aligned = notes[item.examId]
    if (aligned) assert.deepEqual(review.passageNotes, aligned.notes, item.examId)
    if (extra) {
      const items = review.questionExplanations.flatMap(s => s.items)
      for (const [id, text] of Object.entries(extra.items)) {
        assert.deepEqual(items.filter(i => i.questionId === id).map(i => i.text), [text])
        assert.ok(payload.questionOrder.includes(id))
      }
    }
    if (!explanationEntry) {
      assert.ok(aligned && extra, item.examId)
      continue
    }
    const sourcePath = path.resolve(root, 'assets/generated/reading-exams', explanationEntry.script)
    vm.runInContext(fs.readFileSync(sourcePath, 'utf8'), sourceContext)
    const expected = JSON.parse(JSON.stringify(sourceContext.__READING_EXPLANATION_DATA__[explanationEntry.dataKey]))
    if (aligned) expected.passageNotes = aligned.notes
    if (extra && !extra.repairRange) {
      assert.deepEqual(expected.questionExplanations, [])
      assert.deepEqual(Object.keys(extra.items), payload.questionOrder)
      assert.equal(review.questionExplanations.length, 1)
      review.questionExplanations = []
    }
    for (const [i, section] of expected.questionExplanations.entries()) {
      const actual = review.questionExplanations[i]
      if (!section.items.length && actual.items.length) {
        for (const entry of actual.items) {
          assert.equal(Number(payload.questionDisplayMap[entry.questionId]), entry.questionNumber)
          assert.ok(entry.text.split('\n').every(line => section.text.includes(line)))
        }
        actual.items = []
      }
      if (extra?.repairRange && extra.repairRange.start === section.questionRange?.start) {
        for (const s of [actual, section]) s.items = s.items.filter(entry => !(entry.questionId in extra.items))
      }
    }
    assert.deepEqual(review, expected, item.examId)
  }
})

test('shipped carnivorous-plants payload and manifest match a fresh export byte for byte', () => {
  assert.deepEqual(
    fs.readFileSync(path.join(shippingPack, entry.file)),
    fs.readFileSync(path.join(generatedPack, entry.file))
  )
  const shippingManifest = readJson(path.join(shippingPack, 'manifest.json'))
  assert.deepEqual(shippingManifest.entries.find((item) => item.examId === examId), entry)
})

test('32 repaired sources preserve original questions and explanations and ship the reviewed paragraph pairs', () => {
  const alignment = readJson(path.join(root, 'developer/tests/fixtures/reading-source-alignment.json'))
  const hash = value => createHash('sha256').update(value).digest('hex')
  assert.equal(alignment.exams.length, 32)
  assert.equal(alignment.originalUnresolved, 171)
  for (const expected of alignment.exams) {
    const item = manifest.entries.find(item => item.examId === expected.examId)
    const payload = readJson(path.join(generatedPack, item.file))
    assert.deepEqual(fs.readFileSync(path.join(shippingPack, item.file)), fs.readFileSync(path.join(generatedPack, item.file)))
    const registered = {}
    vm.runInNewContext(fs.readFileSync(path.join(root, `assets/generated/reading-exams/${expected.examId}.js`), 'utf8'), {
      __READING_EXAM_DATA__: { register(id, data) { registered[id] = data } }
    })
    const source = JSON.parse(JSON.stringify(registered[expected.examId]))
    const { passage, ...unchanged } = source
    assert.equal(hash(JSON.stringify(unchanged)), expected.unchangedExamSha256, `${expected.examId}: questions, answers and metadata preserved`)
    const block = passage.blocks[0]
    const originalHtml = (block.html || block.bodyHtml).replace(/ id="(?:p[123]-[a-z]+-\d+)-(?:p\d+|heading-\d+)"/g, '')
    assert.equal(hash(originalHtml), expected.originalHtmlSha256, `${expected.examId}: original markup changes only by anchors`)
    vm.runInContext(fs.readFileSync(path.join(explanationRoot, expected.examId + '.js'), 'utf8'), sourceContext)
    const official = sourceContext.__READING_EXPLANATION_DATA__[expected.examId]
    assert.equal(hash(JSON.stringify(official.questionExplanations)), expected.questionExplanationsSha256,
      `${expected.examId}: official question explanations are untouched`)
    const pair = ({label, text}) => ({label, text})
    assert.deepEqual(payload.reviewExplanations.passageNotes.map(pair), expected.alignedParagraphs.map(pair))
    assert.equal(new Set(expected.alignedParagraphs.map(n => n.sourceText)).size, expected.alignedParagraphs.length)
  }
})

test('local diagram media is embedded byte for byte in the hashed shipping payload', () => {
  const media = new Map(fs.readdirSync(path.join(root, 'assets/generated/reading-exams/media'))
    .map((name) => [name, fs.readFileSync(path.join(root, 'assets/generated/reading-exams/media', name)).toString('base64')]))
  const used = new Set()
  for (const item of manifest.entries) {
    const raw = fs.readFileSync(path.join(generatedPack, item.file), 'utf8')
    const payload = JSON.parse(raw)
    const html = [...(payload.passage?.blocks || []).map((block) => block.html || block.bodyHtml || ''),
      ...(payload.questionGroups || []).map((group) => group.bodyHtml || '')].join('\n')
    assert.doesNotMatch(html, /<img\b[^>]*\bsrc=["'](?:\.\/)?media\//i, item.examId)
    for (const match of html.matchAll(/<img\b[^>]*\bsrc=["']data:image\/[^;]+;base64,([^"']+)/gi)) {
      const filename = [...media].find(([, bytes]) => bytes === match[1])?.[0]
      assert.ok(filename, `embedded diagram must match a generated source: ${item.examId}`)
      used.add(filename)
      assert.equal(fs.readFileSync(path.join(shippingPack, item.file), 'utf8'), raw, item.examId)
    }
  }
  assert.equal(used.size, 4)
})

function reviewGetters(payloadValue) {
  const page = fs.readFileSync(path.join(root, 'apps/writing-vue/src/views/PracticeReadingPage.vue'), 'utf8')
  const getters = page.slice(page.indexOf('const officialReviewExplanations ='), page.indexOf('const suiteSequence ='))
  const normalizers = page.slice(page.indexOf('function normalizeOfficialQuestionExplanationSection('), page.indexOf('function resolveAnswerAliases('))
  assert.ok(getters && normalizers, 'Atlas review getters and normalizers must be present')
  const idsSource = fs.readFileSync(path.join(root, 'apps/writing-vue/src/modules/practice-reading/readingQuestionIds.ts'), 'utf8')
  const idsModule = { exports: {} }
  const compiled = ts.transpileModule(idsSource, { compilerOptions: { module: ts.ModuleKind.CommonJS } }).outputText
  new Function('exports', compiled)(idsModule.exports)
  const reviewMode = ref(false)
  const getValues = new Function('computed', 'reviewMode', 'payload', 'normalizeQuestionId', 't', `
    const EXPLANATION_SPLIT_KINDS = new Set(['true_false_not_given'])
    ${normalizers}
    ${getters}
    return { officialPassageNotes, officialQuestionExplanationSections, getGroupOfficialExplanations }
  `)
  return { reviewMode, ...getValues(computed, reviewMode, ref(payloadValue), idsModule.exports.normalizeQuestionId, t) }
}

test('Atlas review receives paragraphs A-I and Q1-Q13 with Q6 displayed as 6', () => {
  const review = reviewGetters(shipped)
  assert.deepEqual(review.officialPassageNotes.value, [])
  assert.deepEqual(review.officialQuestionExplanationSections.value, [])
  review.reviewMode.value = true
  assert.deepEqual(review.officialPassageNotes.value.map((note) => note.label),
    Array.from('ABCDEFGHI', (label) => `Paragraph ${label}`))
  const items = review.officialQuestionExplanationSections.value.flatMap((section) => section.items)
  assert.deepEqual(items.map((item) => item.questionId), shipped.questionOrder)
  assert.deepEqual(items.map((item) => item.questionNumber), Array.from({ length: 13 }, (_, index) => index + 1))
  assert.equal(items.find((item) => item.questionId === 'q6').questionNumber, 6)
  for (const item of items) {
    assert.equal(item.text.match(/答案：([^\n]+)/)?.[1].trim(), shipped.answerKey[item.questionId])
  }
  review.reviewMode.value = false
  assert.deepEqual(review.officialPassageNotes.value, [])
  assert.deepEqual(review.officialQuestionExplanationSections.value, [])
})

test('Atlas still accepts reading payloads without official explanations', () => {
  const { reviewExplanations, ...withoutExplanations } = shipped
  const review = reviewGetters(withoutExplanations)
  review.reviewMode.value = true
  assert.deepEqual(review.officialPassageNotes.value, [])
  assert.deepEqual(review.officialQuestionExplanationSections.value, [])
})

test('official explanations follow internal question IDs even when parts repeat display numbers', () => {
  const review = reviewGetters({
    questionDisplayMap: { q1: '1', q2: '1' },
    reviewExplanations: { questionExplanations: [{
      mode: 'group', text: 'First and second part explanations',
      items: [
        { questionId: 'q2', questionNumber: 1, text: 'Second part only' },
        { questionId: 'q1', questionNumber: 1, text: 'First part only' }
      ]
    }] }
  })
  review.reviewMode.value = true
  for (const [id, expected] of [['q1', 'First part only'], ['q2', 'Second part only']]) {
    const sections = review.getGroupOfficialExplanations({ questionIds: [id], kind: 'sentence_completion' })
    assert.equal(sections.length, 1)
    assert.equal(sections[0].text, '', 'mixed-group text cannot leak another part')
    assert.deepEqual(sections[0].items.map(item => item.text), [expected])
  }
})

test('legacy explanations without IDs use display numbers and explicit paragraph anchors survive normalization', () => {
  const review = reviewGetters({
    questionDisplayMap: { q1: '14' },
    reviewExplanations: {
      passageNotes: [{ label: 'Paragraph A', text: '译文', paragraphId: 'para-A', blockId: 'part-2' }],
      questionExplanations: [{ items: [{ questionNumber: 14, text: 'Legacy explanation' }] }]
    }
  })
  review.reviewMode.value = true
  assert.equal(review.getGroupOfficialExplanations({ questionIds: ['q1'] })[0].items[0].text, 'Legacy explanation')
  assert.equal(review.officialPassageNotes.value[0].paragraphId, 'para-A')
  assert.equal(review.officialPassageNotes.value[0].blockId, 'part-2')
})
