// The source ranks each Part separately and lists the Part groups in order.
export function hotlistPosition(asset, selectedPart) {
  let best = null
  for (const row of asset.hotlist || []) {
    if (selectedPart !== 'all' && row.part !== selectedPart) continue
    if (!/^P[1-4]$/.test(row.part) || !Number.isSafeInteger(row.rank) || row.rank <= 0) continue
    if (!best || row.part < best.part || (row.part === best.part && row.rank < best.rank)) best = row
  }
  return best
}

// Source order: Part, then rank. Unranked cards go last; ties are left to the caller.
export function hotlistComparator(assets, selectedPart) {
  const positions = new Map(assets.map(asset => [asset, hotlistPosition(asset, selectedPart)]))
  return (left, right) => {
    const a = positions.get(left)
    const b = positions.get(right)
    if (!a || !b) return Number(!a) - Number(!b)
    return a.part.localeCompare(b.part) || a.rank - b.rank
  }
}

// Recall entries without a test are not imported, which leaves holes in the ranks.
// Holes are read from the whole synced catalog, since any filtered list has its own.
// sourceCards only says whether the chosen source shows ranked cards at all.
export function hasHotlistGaps(catalog, sourceCards, selectedPart) {
  if (!sourceCards.some(card => hotlistPosition(card, selectedPart))) return false
  const groups = new Map()
  for (const row of catalog.flatMap(card => card.hotlist || [])) {
    if (selectedPart !== 'all' && row.part !== selectedPart) continue
    const key = `${row.albumId}|${row.part}`
    groups.set(key, (groups.get(key) || new Set()).add(row.rank))
  }
  return [...groups.values()].some(ranks => Math.max(...ranks) > ranks.size)
}

export function hotlistRankLabel(asset, selectedPart, showRank) {
  const position = showRank && hotlistPosition(asset, selectedPart)
  return position ? ` #${position.rank}` : ''
}

const percent = new Intl.NumberFormat('zh-CN', { style: 'percent', maximumFractionDigits: 2 })
const isAccuracy = value => Number.isFinite(value) && value >= 0 && value <= 1

export function catalogAverageAccuracy(card, selectedPart) {
  const part = selectedPart === 'all'
    ? (card.parts?.length > 1 ? null : card.parts?.[0] || card.category)
    : selectedPart
  const row = (card.hotlist || []).find(entry => entry.part === part && isAccuracy(entry.averageAccuracy))
  const value = row?.averageAccuracy ?? card.averageAccuracy
  return isAccuracy(value) ? percent.format(value) : ''
}
