// CSV export for the mistake book (UTF-8 BOM so Excel reads Chinese correctly).
const BOM = '\uFEFF'

export function csvCell(value) {
  let text = String(value ?? '')
  if (/^[=+\-@\t\r]/.test(text)) text = `'${text}`
  return /[",\r\n]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text
}

/** headers: 8 labels in column order. listTitle: (listId) => string. */
export function buildMistakeCsv(rows, headers, listTitle = () => '') {
  const lines = [headers, ...rows.map(row => [
    row.term, row.item?.definition, row.item?.phonetic, row.wrongCount, row.lastWrongAnswer,
    row.listId ? listTitle(row.listId) : '', row.lastWrongAt, row.item?.example
  ])]
  return BOM + lines.map(line => line.map(csvCell).join(',')).join('\r\n') + '\r\n'
}

export function downloadCsv(text, filename) {
  const url = URL.createObjectURL(new Blob([text], { type: 'text/csv;charset=utf-8' }))
  const link = document.createElement('a')
  link.href = url
  link.download = filename
  document.body.appendChild(link)
  link.click()
  link.remove()
  setTimeout(() => URL.revokeObjectURL(url), 1000)
}
