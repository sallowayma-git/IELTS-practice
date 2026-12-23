// A PDF file -> [{ number, text, image }] for exam_import_run. pdf.js and its
// worker are loaded on first use and ship with the app.
//
// The CSP allows no WASM, so JPEG2000 pictures may render blank.
import { pageText } from './textLayout.js'
import { needsImage } from './pageSelection.js'

// The limits of the command, see exam_import in ielts-application.
const MAX_PAGES = 60
const MAX_PAGE_TEXT = 20_000
const MAX_IMAGE = 4_000_000
const MAX_TOTAL_IMAGES = 32_000_000
const LONG_SIDE = 1600

export const importError = (code) => Object.assign(new Error(code), { code })

async function loadPdfjs() {
  const [pdfjs, worker] = await Promise.all([
    import('pdfjs-dist/legacy/build/pdf.mjs'),
    import('pdfjs-dist/legacy/build/pdf.worker.min.mjs?url')
  ])
  pdfjs.GlobalWorkerOptions.workerSrc = worker.default
  return pdfjs
}

async function renderJpeg(page) {
  const base = page.getViewport({ scale: 1 })
  const viewport = page.getViewport({ scale: LONG_SIDE / Math.max(base.width, base.height) })
  const canvas = document.createElement('canvas')
  canvas.width = Math.floor(viewport.width)
  canvas.height = Math.floor(viewport.height)
  try {
    await page.render({ canvasContext: canvas.getContext('2d'), viewport }).promise
    const image = canvas.toDataURL('image/jpeg', 0.7)
    return image.length > MAX_IMAGE ? canvas.toDataURL('image/jpeg', 0.45) : image
  } finally {
    canvas.width = 0
    canvas.height = 0
  }
}

// Text drawn as outlines has no text layer either.
const OUTLINED_PATHS = 200

async function hasPicture(page, { OPS }) {
  const { fnArray } = await page.getOperatorList()
  const images = new Set([OPS.paintImageXObject, OPS.paintInlineImageXObject, OPS.paintImageMaskXObject, OPS.paintImageXObjectRepeat])
  return fnArray.some((op) => images.has(op)) || fnArray.filter((op) => op === OPS.constructPath).length > OUTLINED_PATHS
}

async function readPage(pdf, number, activity, pdfjs) {
  const page = await pdf.getPage(number)
  try {
    const content = await page.getTextContent()
    const text = pageText(content.items, page.getViewport({ scale: 1 }).width)
    if (text.length > MAX_PAGE_TEXT) throw importError('import.too_large')
    const wanted = needsImage(text, { activity, hasPicture: await hasPicture(page, pdfjs) })
    return { number, text, image: wanted ? await renderJpeg(page) : null }
  } finally {
    page.cleanup()
  }
}

// One page at a time, to bound memory.
async function readPages(pdf, activity, pdfjs, { signal, onPage }) {
  if (pdf.numPages > MAX_PAGES) throw importError('import.too_many_pages')
  const pages = []
  let imageSize = 0
  for (let number = 1; number <= pdf.numPages; number += 1) {
    if (signal.aborted) throw importError('import.cancelled')
    const page = await readPage(pdf, number, activity, pdfjs)
    imageSize += page.image?.length ?? 0
    if (imageSize > MAX_TOTAL_IMAGES) throw importError('import.too_large')
    pages.push(page)
    onPage(number, pdf.numPages)
  }
  return pages
}

export async function readPdf(file, activity, options) {
  const pdfjs = await loadPdfjs()
  const data = new Uint8Array(await file.arrayBuffer())
  const task = pdfjs.getDocument({ data, isEvalSupported: false })
  try {
    return await readPages(await task.promise, activity, pdfjs, options)
  } catch (error) {
    // Anything pdf.js throws (damaged, password-protected) means the same here.
    if (String(error?.code).startsWith('import.')) throw error
    throw importError('import.unreadable')
  } finally {
    await task.destroy()
  }
}
