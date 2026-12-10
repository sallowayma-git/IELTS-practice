function hasTiming(sentence) {
  return Number.isFinite(sentence.startSeconds) && Number.isFinite(sentence.endSeconds)
    && sentence.startSeconds >= 0 && sentence.endSeconds > sentence.startSeconds
}

export function listeningQuestionLocation(material, questionId, section) {
  const location = material?.questions?.[questionId]
  if (!location?.partId || !Array.isArray(location.sentenceIds) || !location.sentenceIds.length) return null
  const part = material.parts?.find(item => item.id === location.partId && Number(item.section) === section)
  if (!part) return null

  const requested = new Set(location.sentenceIds)
  const paragraphs = (part.paragraphs || []).map(paragraph => ({
    ...paragraph,
    sentences: (paragraph.sentences || []).filter(sentence => requested.has(sentence.id))
  })).filter(paragraph => paragraph.sentences.length)
  const sentences = paragraphs.flatMap(paragraph => paragraph.sentences)
  if (!sentences.length) return null

  // A stale/incomplete mapping may still locate text, but must not seek audio.
  const hasRange = sentences.length === requested.size && sentences.every(hasTiming)
  const range = hasRange ? {
    start: Math.min(...sentences.map(sentence => sentence.startSeconds)),
    end: Math.max(...sentences.map(sentence => sentence.endSeconds))
  } : null
  return { paragraphs, sentenceIds: sentences.map(sentence => sentence.id), range }
}

const RESULT_CLASSES = ['option-correct', 'option-wrong', 'is-correct', 'is-wrong', 'correct', 'wrong', 'dropzone-filled']
const RESULT_ATTRIBUTES = ['data-answer-key', 'data-correct-answer', 'data-user-answer', 'data-correct', 'data-result-filled']

// Question HTML is already validated by the asset loader. Clear any persisted
// control state before mounting it in the answer-free view.
export function questionOnlyHtml(html) {
  if (!html || typeof document === 'undefined') return ''
  const template = document.createElement('template')
  template.innerHTML = html
  const tree = template.content
  tree.querySelectorAll('.correct-answer, .user-answer, .answer-explanation').forEach(node => node.remove())
  tree.querySelectorAll(RESULT_CLASSES.map(name => `.${name}`).join(',')).forEach(node => {
    node.classList.remove(...RESULT_CLASSES)
    node.removeAttribute('title')
    node.removeAttribute('aria-label')
    node.removeAttribute('style')
    if (node.hasAttribute('data-result-filled')) node.textContent = ''
  })
  tree.querySelectorAll(RESULT_ATTRIBUTES.map(name => `[${name}]`).join(',')).forEach(node => {
    RESULT_ATTRIBUTES.forEach(name => node.removeAttribute(name))
  })
  tree.querySelectorAll('input, select, textarea, option').forEach(control => {
    for (const name of ['checked', 'selected', 'aria-checked', 'aria-selected', 'aria-invalid', 'aria-description', 'aria-describedby', 'aria-valuetext', 'title']) {
      control.removeAttribute(name)
    }
    if (control.matches('textarea')) control.textContent = ''
    if (control.matches('input:not([type="radio"]):not([type="checkbox"])')) {
      control.removeAttribute('value')
      if (!/^\d+$/.test(control.getAttribute('placeholder') || '')) control.removeAttribute('placeholder')
    }
    if (control.matches('select')) control.size = Math.max(2, Math.min(6, control.options.length))
    const label = control.getAttribute('aria-label')
    if (label && !/^(?:question\s+)?\d+(?:\s*[-–]\s*\d+)?$/i.test(label)) control.removeAttribute('aria-label')
  })
  return template.innerHTML
}
