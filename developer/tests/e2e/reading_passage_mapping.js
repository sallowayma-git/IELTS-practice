import { createApp, h, ref, nextTick } from 'vue'
import ReadingPassagePane from '/src/modules/practice-reading/components/ReadingPassagePane.vue'
import { mountPassageNotes } from '/src/modules/practice-reading/passageNotes.js'
import '/src/modules/reading-unified/styles/unified.css'

const root = new URL('../../../', import.meta.url).href.replace(/\/?$/, '/')
const load = id => fetch(`${root}assets/resource-pack/reading/payloads/${id}.json`).then(r => r.json())
const checks = []
const assert = (condition, message) => { if (!condition) throw Error(message); checks.push(message) }
const source = document.createElement('article')
// Atlas does not carry EVO's historical DOM IDs. Verify the exact English
// paragraph within its block in both the standalone and mounted Vue tests.
function reviewedParagraph(container, expected) {
  const matches = [...container.querySelectorAll('.passage-block p, .passage-block h4, .passage-block h5')]
    .filter(node => node.closest('.passage-block').dataset.blockId === expected.blockId
      && node.textContent.replace(/\s+/g, ' ').trim() === expected.sourceText)
  return matches.length === 1 ? matches[0] : null
}
const setSource = payload => {
  source.innerHTML = payload.passage.blocks.map(b => `<section class="passage-block" data-block-id="${b.blockId}">${b.html || b.bodyHtml}</section>`).join('')
}
try {
  for (const [id, count] of [['p1-low-61', 9], ['p1-high-01', 8], ['p1-high-110', 7], ['p1-high-05', 9],
    ['p1-high-101', 10], ['p3-high-04', 9], ['p3-medium-169', 5], ['p1-low-69', 6], ['p1-low-149', 6]]) {
    const payload = await load(id)
    setSource(payload)
    const controls = [...source.querySelectorAll('[data-question], input, select')]
    const notes = payload.reviewExplanations.passageNotes
    const original = source.textContent
    const unmatched = mountPassageNotes(source, [...notes].reverse())
    assert(unmatched.length === 0, `${id}: all ${count} translations mapped`)
    const cards = [...source.querySelectorAll('[data-reading-inline-note]')]
    assert(cards.length === count, `${id}: no duplicate or missing translation`)
    assert(cards.map(c => c.firstElementChild.textContent).join('|') === notes.map(n => n.label).join('|'), `${id}: reversed response retains passage order`)
    assert(cards.every(c => c.previousElementSibling.matches('p, .paragraph-wrapper')), `${id}: each translation follows its source paragraph`)
    mountPassageNotes(source, [])
    assert(source.textContent === original && controls.every(c => source.contains(c)), `${id}: text and answer nodes survive injection and reset`)
  }
  source.innerHTML = '<p data-paragraph="A">Alpha</p><p data-paragraph="B">Beta</p><p data-paragraph="C">Gamma</p>'
  mountPassageNotes(source, [{label:'Paragraph C',text:'丙'}, {label:'Paragraph A',text:'甲'}])
  assert(source.querySelector('[data-paragraph="B"]').nextElementSibling.textContent === 'Gamma', 'missing B translation does not shift C')
  source.innerHTML = '<p data-paragraph="A">Part one</p><p data-paragraph="A">Part two</p>'
  assert(mountPassageNotes(source, [{label:'Paragraph A',text:'uncertain'}]).length === 1, 'duplicate paragraph labels are not guessed')
  source.innerHTML = '<section class="passage-block" data-block-id="part-1"><p data-paragraph="A">First</p></section><section class="passage-block" data-block-id="part-2"><p data-paragraph="A">Second</p></section>'
  mountPassageNotes(source, [{blockId:'part-2',label:'Paragraph A',text:'第二部分'}])
  assert(source.querySelector('[data-reading-inline-note]').closest('section').dataset.blockId === 'part-2', 'block identity scopes repeated paragraph labels')
  source.querySelector('[data-block-id="part-2"] p').dataset.paragraph = 'B'
  assert(mountPassageNotes(source, [{blockId:'part-2',label:'Paragraph A',text:'wrong block'}]).length === 1, 'missing paragraph in a block never maps to another block')
  source.innerHTML = '<p><strong>A</strong> Alpha</p><p><strong>B</strong> Beta</p>'
  const selection = document.createRange()
  selection.selectNodeContents(source.firstElementChild)
  const highlight = document.createElement('span'); highlight.className = 'hl'
  selection.surroundContents(highlight)
  mountPassageNotes(source, [{label:'Paragraph A',text:'甲'}, {label:'Paragraph B',text:'乙'}])
  assert(source.querySelectorAll('[data-reading-inline-note]').length === 2 && source.contains(highlight), 'existing full-paragraph highlight preserves paragraph identity and markup')
  source.innerHTML = '<p id="target">First</p><p>Second</p>'
  mountPassageNotes(source, [{paragraphId:'target',label:'Semantic label',text:'<img src=x onerror=alert(1)>'}])
  assert(!source.querySelector('img') && source.querySelector('#target').nextElementSibling.textContent.includes('<img'), 'explicit paragraph ID preserves literal translation text')
  source.innerHTML = '<p id="intro"><em>Subtitle</em></p><p id="body">Body</p><p id="footnote">* Footnote</p><h4 id="heading">Heading</h4>'
  assert(mountPassageNotes(source, [
    {paragraphId:'intro',text:'导语'}, {paragraphId:'footnote',text:'脚注'}, {paragraphId:'heading',text:'标题'}
  ]).length === 0, 'explicit IDs address subtitles, footnotes and headings without changing legacy ordinals')
  assert(mountPassageNotes(source, [{paragraphId:'missing',label:'Paragraph 1',text:'Wrong'}]).length === 1,
    'stale explicit ID never falls back to a guessed paragraph')
  const alignment = await fetch(`${root}developer/tests/fixtures/reading-source-alignment.json`).then(r => r.json())
  for (const exam of alignment.exams) {
    const payload = await load(exam.examId); setSource(payload)
    const controls = [...source.querySelectorAll('input, select, [data-question]')]
    const original = source.innerHTML
    const notes = payload.reviewExplanations.passageNotes
    assert(mountPassageNotes(source, [...notes].reverse()).length === 0, `${exam.examId}: repaired source has no unresolved translation`)
    for (const expected of exam.alignedParagraphs) {
      const paragraph = reviewedParagraph(source, expected)
      const card = paragraph?.nextElementSibling
      assert(paragraph?.textContent.replace(/\s+/g, ' ').trim() === expected.sourceText,
        `${exam.examId}/${expected.paragraphId}: reviewed original text is unchanged`)
      assert(card?.hasAttribute('data-reading-inline-note') && card.lastElementChild.textContent === expected.text,
        `${exam.examId}/${expected.paragraphId}: correct translation follows its exact source node`)
    }
    mountPassageNotes(source, notes)
    assert(source.querySelectorAll('[data-reading-inline-note]').length === notes.length, `${exam.examId}: reinjection is idempotent`)
    mountPassageNotes(source, [])
    assert(source.innerHTML === original && controls.every(c => source.contains(c)), `${exam.examId}: original DOM and answer controls are preserved`)
  }
  const payload = await load('p1-low-61')
  const notes = ref([])
  const blocks = ref(payload.passage.blocks)
  createApp({ render: () => h(ReadingPassagePane, {passageBlocks:blocks.value, officialPassageNotes:notes.value}) }).mount('#app')
  await nextTick()
  const first = document.querySelector('.passage-block p')
  notes.value = payload.reviewExplanations.passageNotes
  await nextTick()
  assert(document.querySelectorAll('#app [data-reading-inline-note]').length === 9, 'Vue injects nine notes after review arrives')
  notes.value = [...payload.reviewExplanations.passageNotes].reverse()
  await nextTick()
  assert(document.querySelectorAll('#app [data-reading-inline-note]').length === 9 && first === document.querySelector('.passage-block p'), 'Vue reinjection retains original nodes without duplicate cards')
  notes.value = []; await nextTick()
  assert(document.querySelectorAll('#app .reading-passage-explanation').length === 0, 'Vue reset removes review translations')
  const bodySource = await load('p1-high-194')
  blocks.value = bodySource.passage.blocks
  notes.value = bodySource.reviewExplanations.passageNotes; await nextTick()
  assert(document.querySelectorAll('#app [data-reading-inline-note]').length === 8, 'legacy bodyHtml source renders original text and all translations')
  blocks.value = payload.passage.blocks
  notes.value = payload.reviewExplanations.passageNotes; await nextTick()
  for (const exam of alignment.exams) {
    const data = await load(exam.examId)
    blocks.value = data.passage.blocks
    notes.value = [...data.reviewExplanations.passageNotes].reverse()
    await nextTick()
    assert(document.querySelectorAll('#app [data-reading-inline-note]').length === exam.alignedParagraphs.length,
      `${exam.examId}: Vue renders every repaired note with html or bodyHtml source`)
    assert(!document.querySelector('#app [data-reading-official-passage-explanations]'), `${exam.examId}: no bottom fallback in live component`)
    for (const expected of exam.alignedParagraphs) {
      const node = reviewedParagraph(document.querySelector('#app'), expected)
      assert(node?.nextElementSibling?.lastElementChild?.textContent === expected.text,
        `${exam.examId}/${expected.paragraphId}: live Vue component retains reviewed pairing`)
    }
  }
  const manifest = await fetch(`${root}assets/resource-pack/reading/manifest.json`).then(r => r.json())
  const audit = { total: 0, mapped: 0, unresolved: [] }
  for (const entry of manifest.entries) {
    const data = await load(entry.examId)
    const entries = data.reviewExplanations?.passageNotes || []
    if (!entries.length) continue
    setSource(data)
    const unmatched = mountPassageNotes(source, entries)
    const mounted = source.querySelectorAll('[data-reading-inline-note]').length
    assert(mounted + unmatched.length === entries.length, `${entry.examId}: every note is mapped or retained`)
    audit.total += entries.length
    audit.mapped += mounted
    if (unmatched.length) audit.unresolved.push({ id: entry.examId, labels: unmatched.map(n => n.label) })
  }
  assert(audit.unresolved.length === 0 && audit.total === audit.mapped, 'entire local reading library has zero unresolved translations')
  const report = document.createElement('pre')
  report.id = 'audit'
  report.textContent = JSON.stringify(audit, null, 2)
  document.body.append(report)
  document.querySelector('#result').textContent = `PASS ${checks.length}\n${checks.join('\n')}`
  const preview = document.querySelector('#preview')
  for (const exam of alignment.exams) {
    const option = document.createElement('option')
    option.value = exam.examId; option.textContent = exam.examId
    preview.append(option)
  }
  const show = async id => {
    const data = await load(id)
    blocks.value = data.passage.blocks; notes.value = data.reviewExplanations.passageNotes
    await nextTick()
    document.querySelector('#app #left').scrollTop = 0
  }
  preview.addEventListener('change', () => show(preview.value))
  await show(preview.value)
} catch (error) {
  document.querySelector('#result').textContent = `FAIL ${error.stack}\n${checks.join('\n')}`
}
