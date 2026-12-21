// Keyboard navigation over date groups laid out as a grid with `columns` columns.
function locate(groups, id) {
  for (let g = 0; g < groups.length; g++) {
    const i = groups[g].rows.findIndex(row => row.itemId === id)
    if (i >= 0) return [g, i]
  }
  return null
}

const lastRowStart = (len, columns) => Math.floor((len - 1) / columns) * columns

function up(groups, g, i, columns) {
  if (i >= columns) return groups[g].rows[i - columns]
  if (g === 0) return groups[g].rows[i]
  const prev = groups[g - 1].rows
  return prev[Math.min(lastRowStart(prev.length, columns) + (i % columns), prev.length - 1)]
}

function down(groups, g, i, columns) {
  const rows = groups[g].rows
  if (i + columns < rows.length) return rows[i + columns]
  if (i < lastRowStart(rows.length, columns)) return rows[rows.length - 1]
  if (g === groups.length - 1) return rows[i]
  const next = groups[g + 1].rows
  return next[Math.min(i % columns, next.length - 1)]
}

/** Row the key moves to, or null when the key is not a navigation key. */
export function navigate(groups, currentId, key, columns) {
  const flat = groups.flatMap(group => group.rows)
  if (!flat.length) return null
  if (key === 'Home') return flat[0]
  if (key === 'End') return flat[flat.length - 1]
  const at = locate(groups, currentId)
  if (!at) return flat[0]
  const flatIndex = flat.findIndex(row => row.itemId === currentId)
  if (key === 'ArrowLeft') return flat[Math.max(0, flatIndex - 1)]
  if (key === 'ArrowRight') return flat[Math.min(flat.length - 1, flatIndex + 1)]
  if (key === 'ArrowUp') return up(groups, at[0], at[1], Math.max(1, columns))
  if (key === 'ArrowDown') return down(groups, at[0], at[1], Math.max(1, columns))
  return null
}
