import assert from 'node:assert/strict'
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { test } from 'node:test'
import {
  LAN_BLOCKED_NAV_KEYS, LAN_BLOCKED_ROUTE_NAMES, LAN_BLOCKED_SOURCES, LAN_HIDDEN_FEATURES
} from '../../../apps/writing-vue/src/utils/lan-mode.js'
import { NAV_ITEMS } from '../../../apps/writing-vue/src/config/nav-items.js'

// The LAN sets name things that exist today. A rename must not silently turn a gate into a no-op.
const root = new URL('../../../apps/writing-vue/src/', import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1')
const decoded = decodeURIComponent(root)

function sources(dir) {
  return readdirSync(dir).flatMap((entry) => {
    const path = join(dir, entry)
    if (statSync(path).isDirectory()) return sources(path)
    return /\.(vue|js|ts)$/.test(entry) && !path.endsWith('lan-mode.js') ? [readFileSync(path, 'utf8')] : []
  })
}

const all = sources(decoded).join('\n')
const main = readFileSync(join(decoded, 'main.js'), 'utf8')

test('every blocked route name is a real route', () => {
  for (const name of LAN_BLOCKED_ROUTE_NAMES) assert.match(main, new RegExp(`name: '${name}'`), name)
})

test('every blocked nav key is a real nav entry', () => {
  const entries = NAV_ITEMS.flatMap(item => [item, ...(item.sub ?? [])])
  for (const key of LAN_BLOCKED_NAV_KEYS) assert.ok(entries.some(item => item.key === key), key)
})

test('every blocked source is still a library source', () => {
  for (const source of LAN_BLOCKED_SOURCES) assert.ok(all.includes(`'${source}'`), source)
})

test('every hidden feature is asked for by some component', () => {
  for (const feature of LAN_HIDDEN_FEATURES) assert.ok(all.includes(`lanHides('${feature}')`), feature)
})

test('the desktop-only backup status probe is skipped on the tablet', () => {
  const app = readFileSync(join(decoded, 'App.vue'), 'utf8')
  assert.match(app, /if \(!isLanMode\(\)\) getBackupStatus\(\)/)
})
