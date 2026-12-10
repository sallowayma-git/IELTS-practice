import { acceptedSpellings } from './spellingMatch.js'

// Character diff for red-letter feedback. kinds: ok | missing | wrong | extra.
// `missing` carries the expected char, `wrong` the typed char (+ `expected`), `extra` the typed char.

function lcsTable(a, b) {
  const table = Array.from({ length: a.length + 1 }, () => new Array(b.length + 1).fill(0))
  for (let i = a.length - 1; i >= 0; i--) {
    for (let j = b.length - 1; j >= 0; j--) {
      table[i][j] = a[i] === b[j] ? table[i + 1][j + 1] + 1 : Math.max(table[i + 1][j], table[i][j + 1])
    }
  }
  return table
}

function alignOps(a, b) {
  const table = lcsTable(a, b)
  const ops = []
  let i = 0
  let j = 0
  while (i < a.length || j < b.length) {
    if (i < a.length && j < b.length && a[i] === b[j]) ops.push(['ok', i++, j++])
    else if (j >= b.length || (i < a.length && table[i + 1][j] >= table[i][j + 1])) ops.push(['missing', i++, -1])
    else ops.push(['extra', -1, j++])
  }
  return ops
}

// A run of missing + extra between two matches is a substitution, not two edits.
function pairSubstitutions(ops, expected, typed) {
  const out = []
  for (let k = 0; k < ops.length;) {
    if (ops[k][0] === 'ok') { out.push({ char: typed[ops[k][2]], kind: 'ok' }); k++; continue }
    const gap = []
    while (k < ops.length && ops[k][0] !== 'ok') gap.push(ops[k++])
    const lost = gap.filter(op => op[0] === 'missing').map(op => expected[op[1]])
    const added = gap.filter(op => op[0] === 'extra').map(op => typed[op[2]])
    out.push(...gapEdits(lost, added))
  }
  return out
}

function gapEdits(lost, added) {
  const pairs = Math.min(lost.length, added.length)
  const edits = []
  for (let n = 0; n < pairs; n++) edits.push({ char: added[n], kind: 'wrong', expected: lost[n] })
  for (const char of lost.slice(pairs)) edits.push({ char, kind: 'missing' })
  for (const char of added.slice(pairs)) edits.push({ char, kind: 'extra' })
  return edits
}

function wordDiff(expected, typed) {
  const want = [...expected]
  const got = [...typed]
  const lower = text => text.map(char => char.toLowerCase())
  const ops = alignOps(lower(want), lower(got))
  return pairSubstitutions(ops, want, got)
}

export function letterDiff(expected, typed) {
  const want = String(expected ?? '').trim().split(/\s+/).filter(Boolean)
  const got = String(typed ?? '').trim().split(/\s+/).filter(Boolean)
  const out = []
  const words = Math.max(want.length, got.length)
  for (let n = 0; n < words; n++) {
    if (n > 0) out.push({ char: ' ', kind: 'ok' })
    out.push(...wordDiff(want[n] ?? '', got[n] ?? ''))
  }
  return out
}

/** Diff against whichever accepted variant of the term the typed text is closest to. */
export function closestDiff(term, typed) {
  const edits = diff => diff.filter(part => part.kind !== 'ok').length
  const diffs = acceptedSpellings(term).filter(variant => variant.trim()).map(variant => letterDiff(variant.trim(), typed))
  if (!diffs.length) return letterDiff(term, typed)
  return diffs.reduce((best, diff) => (edits(diff) < edits(best) ? diff : best))
}
