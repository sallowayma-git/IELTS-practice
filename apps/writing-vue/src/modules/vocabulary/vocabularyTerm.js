export function vocabularyTerm(value) {
  const term = String(value || '').trim().replace(/’/gu, "'")
  return /^[a-z]+(?:[-'][a-z]+)*$/iu.test(term) && term.length <= 60 ? term : ''
}
