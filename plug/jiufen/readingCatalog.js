// Verified against both catalogs' question groups and representative questions.
const VERIFIED_BINDINGS = new Map([
  ['2017137445860642818', { localId: 'p1-medium-63' }],
  ['2028322598247038978', { localId: 'p1-high-230' }], // 6 blanks, 7 judgement questions
  ['2051168670866575362', { localId: 'p1-high-231' }], // 3 blanks, 5 judgement, 5 flowchart
  ['2017137445936140291', { localId: 'p2-low-140', duplicateId: 'p2-low-051' }],
  ['2026968243518406658', { localId: 'p2-low-147', duplicateId: 'p2-medium-058' }]
])
const reservedLocalIds = new Set([...VERIFIED_BINDINGS.values()].map(binding => binding.localId))

const isZjiaAlbum = album => /^Z(?:家|\+)\s*阅读/iu.test(String(album.title || '').normalize('NFKC').trim())

function titlePartKey(title, part) {
  if (!/^P[1-3]$/.test(part)) return null
  if (/\{\{.*?\}\}/u.test(title)) return null
  const normalized = String(title || '').normalize('NFKC')
    .split(/\p{Script=Han}/u, 1)[0]
    .toLowerCase()
    .replace(/['’‘]/gu, '')
    .replace(/[^\p{Script=Latin}\p{Mark}\p{Number}]+/gu, ' ')
    .trim()
    .replace(/\s+(?:v|version)\s*\d+$/u, '')
  return normalized ? `${part}:${normalized}` : null
}

function indexUnique(cards, keyOf) {
  const unique = new Map()
  for (const card of cards) {
    const key = keyOf(card)
    if (key) unique.set(key, unique.has(key) ? null : card)
  }
  return unique
}

export function combineJiufenReading(localCards, remoteCards) {
  const albumIds = new Set(remoteCards.flatMap(card => (card.albums || []).filter(isZjiaAlbum).map(album => album.id)))
  const remote = remoteCards.map(card => ({
    ...card,
    zjia: (card.albums || []).some(isZjiaAlbum) || (card.hotlist || []).some(row => albumIds.has(row.albumId))
  }))
  const remoteKey = card => (card.zjia || card.hotlist?.length) && card.parts?.length === 1
    && titlePartKey(card.title, card.parts[0])
  const local = localCards.filter(card => card.sourceKind === 'builtin' && !card.pdfOnly)
  const localById = new Map(local.map(card => [card.id, card]))
  const localByTitle = indexUnique(local, card => titlePartKey(card.title, card.category))
  const remoteByTitle = indexUnique(remote, remoteKey)
  const matches = new Map()
  const matchedDuplicates = new Set()
  const unmatched = []

  for (const card of remote) {
    const binding = VERIFIED_BINDINGS.get(card.unitId)
    const key = remoteKey(card)
    const candidate = binding ? localById.get(binding.localId) : remoteByTitle.get(key) === card && localByTitle.get(key)
    if (!candidate || card.parts?.length !== 1 || candidate.category !== card.parts[0]
      || (!binding && reservedLocalIds.has(candidate.id))) {
      unmatched.push(card)
      continue
    }
    matches.set(candidate.id, card)
    if (binding?.duplicateId) matchedDuplicates.add(binding.duplicateId)
  }

  return [...localCards.filter(card => !matchedDuplicates.has(card.id)).map(card => {
    const match = matches.get(card.id)
    return match ? {
      ...card,
      jiufenUnitId: match.unitId,
      ...(VERIFIED_BINDINGS.get(match.unitId)?.localId === card.id ? { verifiedJiufenUnitId: match.unitId } : {}),
      zjia: match.zjia,
      hotlist: match.hotlist,
      averageAccuracy: match.averageAccuracy,
      sourceTags: match.zjia ? ['Z家阅读'] : match.sourceTags
    } : card
  }), ...unmatched]
}

export function matchesReadingSource(card, source) {
  if (source === 'all') return true
  if (source === 'zjia-reading') return card.zjia === true
  if (source === 'jiufen') return card.provider === source || Boolean(card.jiufenUnitId)
  return (card.provider || 'local') === source
}

const percent = new Intl.NumberFormat('zh-CN', { style: 'percent', maximumFractionDigits: 2 })
const isAccuracy = value => Number.isFinite(value) && value >= 0 && value <= 1

export function readingAverageAccuracy(card, selectedPart) {
  const part = selectedPart === 'all'
    ? (card.parts?.length > 1 ? null : card.parts?.[0] || card.category)
    : selectedPart
  const row = (card.hotlist || []).find(entry => entry.part === part && isAccuracy(entry.averageAccuracy))
  const value = row?.averageAccuracy ?? card.averageAccuracy
  return isAccuracy(value) ? percent.format(value) : ''
}
