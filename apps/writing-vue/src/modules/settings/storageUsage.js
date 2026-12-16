// Operational payload and free pages are inside SQLite, never extra slices.
const SLICES = [
  ['database', 'var(--anth-accent)'],
  ['snapshots', '#568779'],
  ['attachments', '#d5a342'],
  ['wal', '#7986b1']
]

export function storageChart(usage) {
  const total = SLICES.reduce((sum, [key]) => sum + usage[key], 0)
  let offset = 0
  const stops = []
  const rows = SLICES.map(([key, color]) => {
    const bytes = usage[key]
    const share = total ? bytes * 100 / total : 0
    if (bytes) stops.push(`${color} ${offset}% ${offset + share}%`)
    offset += share
    const percent = share > 0 && share < 0.1 ? '<0.1%' : Number(share.toFixed(1)) + '%'
    return { key, color, bytes, percent }
  })
  return { total, rows, fill: total ? `conic-gradient(${stops.join(', ')})` : 'var(--anth-rule)' }
}

export function formatBytes(bytes) {
  const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB']
  const index = bytes ? Math.min(Math.floor(Math.log2(bytes) / 10), units.length - 1) : 0
  return (bytes / 1024 ** index).toFixed(index ? 1 : 0) + ' ' + units[index]
}
