const MAX_SIDE = 1600
const TYPES = ['image/png', 'image/jpeg', 'image/webp']

export const IMAGE_ACCEPT = TYPES.join(',')

/** A png, jpeg or webp file as a data URL no larger than 1600 px a side. */
export async function readImage(file) {
  if (!TYPES.includes(file.type)) throw new Error('unsupported image')
  const bitmap = await createImageBitmap(file)
  const scale = Math.min(1, MAX_SIDE / Math.max(bitmap.width, bitmap.height))
  const canvas = document.createElement('canvas')
  canvas.width = Math.max(1, Math.round(bitmap.width * scale))
  canvas.height = Math.max(1, Math.round(bitmap.height * scale))
  canvas.getContext('2d').drawImage(bitmap, 0, 0, canvas.width, canvas.height)
  bitmap.close()
  return canvas.toDataURL(file.type, 0.9)
}
