// Verified against both catalogs' question groups and representative questions.
const VERIFIED_BINDINGS = new Map([
  ['2017137445860642818', { localId: 'p1-medium-63' }],
  ['2028322598247038978', { localId: 'p1-high-230' }], // 6 blanks, 7 judgement questions
  ['2051168670866575362', { localId: 'p1-high-231' }], // 3 blanks, 5 judgement, 5 flowchart
  ['2017137445936140291', { localId: 'p2-low-140', duplicateId: 'p2-low-051' }],
  ['2026968243518406658', { localId: 'p2-low-147', duplicateId: 'p2-medium-058' }]
])
const isZjiaAlbum = album => /^Z(?:家|\+)\s*阅读/iu.test(String(album.title || '').normalize('NFKC').trim())

export function combineJiufenReading(localCards, remoteCards) {
  const albumIds = new Set(remoteCards.flatMap(card => (card.albums || []).filter(isZjiaAlbum).map(album => album.id)))
  const remote = remoteCards.map(card => ({
    ...card,
    zjia: (card.albums || []).some(isZjiaAlbum) || (card.hotlist || []).some(row => albumIds.has(row.albumId))
  }))
  const local = localCards.filter(card => card.sourceKind === 'builtin' && !card.pdfOnly)
  const localById = new Map(local.map(card => [card.id, card]))
  const matches = new Map()
  const matchedDuplicates = new Set()
  const unmatched = []

  for (const card of remote) {
    // Same title and Part can describe different questions. Only a verified pair
    // may share the local practice link, ranking and completion history.
    const binding = VERIFIED_BINDINGS.get(card.unitId)
    const candidate = binding && localById.get(binding.localId)
    if (!candidate || card.parts?.length !== 1 || candidate.category !== card.parts[0]) {
      unmatched.push(card)
      continue
    }
    matches.set(candidate.id, card)
    if (binding.duplicateId) matchedDuplicates.add(binding.duplicateId)
  }

  return [...localCards.filter(card => !matchedDuplicates.has(card.id)).map(card => {
    const match = matches.get(card.id)
    return match ? {
      ...card,
      jiufenUnitId: match.unitId,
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
