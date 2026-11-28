import config from '../../../apps/writing-vue/vite.config.js'
import { fileURLToPath } from 'node:url'

// Developer-only fixture server: allow real source payloads and the Vue component harness.
// From apps/writing-vue: npm run dev -- --config ../../developer/tests/e2e/reading-mapping.vite.config.mjs
// Open /@fs/<absolute repo path>/developer/tests/e2e/reading_passage_mapping.html; #result must say PASS.
export default {
  ...config,
  server: { host: '127.0.0.1', port: 1422, fs: { allow: [fileURLToPath(new URL('../../../', import.meta.url))] } }
}
