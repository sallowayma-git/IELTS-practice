// What the transcript's looked-up word becomes after a selection change or a click.
// A collapse alone never clears it: pressing the lookup button can collapse the
// selection before its click fires. Only a click in the pane does.
export function nextTranscriptWord(current, { type, collapsed, candidate = null }) {
  if (type === 'click') return collapsed ? null : current
  if (collapsed) return current
  return candidate
}
