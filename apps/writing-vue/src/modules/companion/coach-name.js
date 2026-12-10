// The coach's display name, kept free of `@/` imports so the nav catalog can read it.
import { ref } from 'vue'
import { t } from '../../i18n/index.js'

const stored = ref('')

export const setCoachName = (name) => { stored.value = String(name || '').trim() }
export const coachDisplayName = () => stored.value || t('companion.default-name')
