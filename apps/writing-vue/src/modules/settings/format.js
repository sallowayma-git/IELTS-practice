import { formatUiNumber } from '@/i18n/index.js'

export function formatBytes(n) {
  const num = Number(n) || 0
  if (num < 1024) return `${formatUiNumber(num)} B`
  if (num < 1024 * 1024) return `${formatUiNumber(num / 1024, { maximumFractionDigits: 1 })} KB`
  return `${formatUiNumber(num / (1024 * 1024), { maximumFractionDigits: 1 })} MB`
}
