export function suiteDisplayQuestionCount(label) {
  const [start, end] = String(label || '').match(/\d+/g)?.map(Number) || []
  return end > start ? end - start + 1 : 1
}

// Display-only projection. Never mutate name/id/data-question or source aliases.
export function projectSuiteHtml(html, sourceMap, displayMap, questionBody = false) {
  if (!html || !displayMap || !Object.keys(displayMap).length) return html
  const numbers = new Map()
  for (const [id, label] of Object.entries(displayMap)) {
    const source = String(sourceMap?.[id] || id.replace(/^q/, '')).match(/\d+/g)?.map(Number) || []
    const target = String(label).match(/\d+/g)?.map(Number) || []
    if (!source.length || !target.length) continue
    const length = Math.max(source.length > 1 ? source[1] - source[0] + 1 : 1, target.length > 1 ? target[1] - target[0] + 1 : 1)
    for (let i = 0; i < length; i++) numbers.set(String(source[0] + i), String(target[0] + i))
  }
  const doc = new DOMParser().parseFromString(html, 'text/html')
  const projectReferences = text => text.replace(/\b(Questions?\s+|boxes\s+|Answer for\s+|Q)(\d+(?:\s*(?:[-–]|and)\s*\d+)*)/gi,
    (_all, prefix, range) => prefix + range.replace(/\d+/g, n => numbers.get(n) || n))
  const walker = doc.createTreeWalker(doc.body, NodeFilter.SHOW_TEXT)
  const nodes = []
  while (walker.nextNode()) nodes.push(walker.currentNode)
  for (const node of nodes) {
    const text = node.textContent
    const parent = node.parentElement
    if (parent.closest('script,style,option')) continue
    // Numeric labels only in explicit label elements; ordinary passage numbers
    // (years, quantities, option text) are never globally renumbered.
    const label = /^\s*(?:Q\s*)?\d+(?:\s*[-–]\s*\d+)?[.:)]?\s*$/.test(text)
      && (parent.matches('strong,b,label,.question-number,.q-number,.question-num,.q-num,.matching-num') || parent.hasAttribute('data-question-number'))
    if (label) node.textContent = text.replace(/\d+/g, n => numbers.get(n) || n)
    else {
      node.textContent = projectReferences(text)
      if (questionBody && parent.matches('p,li,.flowchart-box') && !parent.closest('.options,.option-list')) {
        const pattern = node === parent.firstChild && parent.querySelector('input,select,textarea') ? /^(\s*)(\d+)([.)]?\s)/ : /^(\s*)(\d+)([.)]\s)/
        node.textContent = node.textContent.replace(pattern, (_all, space, n, suffix) => space + (numbers.get(n) || n) + suffix)
      }
    }
  }
  for (const element of doc.body.querySelectorAll('[placeholder],[title],[aria-label]')) {
    const question = element.matches('input,select,textarea') && displayMap[element.getAttribute('name')]
    for (const attr of ['placeholder', 'title', 'aria-label']) {
      const label = element.getAttribute(attr)
      if (label == null) continue
      // Jiufen's native controls carry a bare question number. Keep name/id
      // untouched so grading and draft restoration still use the source key.
      const numeric = question && attr !== 'title' && /^\d+$/.test(label)
      element.setAttribute(attr, numeric ? question : projectReferences(label))
    }
  }
  return doc.body.innerHTML
}
