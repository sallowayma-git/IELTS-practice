// Which pages the model must see as a picture (PDF2Test's rules). The rest go as
// text only, which costs far less.

// A shorter text layer cannot be a page of prose: a scan, a short answer key, or a blank page.
export const SPARSE_TEXT_CHARS = 200

// Their text layer can lose which cell or step a blank belongs to.
const PICTURE_CUES = [
  'complete the table', 'complete the flow',
  'label the map', 'label the plan', 'label the diagram', 'map below', 'plan below',
  'diagram below', 'graph below', 'chart below', 'map on the'
]

// Listening forms and notes need their layout even with a good text layer.
const LISTENING_LAYOUT_CUES = [
  'complete the form', 'complete the notes', 'complete the summary'
]

export function needsImage(text, { activity, hasPicture = false }) {
  const flat = text.toLowerCase().split(/\s+/).filter(Boolean).join(' ')
  // A blank page must not stop a model that reads text only.
  if (flat.length < SPARSE_TEXT_CHARS && hasPicture) return true
  if (PICTURE_CUES.some((cue) => flat.includes(cue))) return true
  if (activity !== 'listening') return false
  return hasPicture || LISTENING_LAYOUT_CUES.some((cue) => flat.includes(cue))
}
