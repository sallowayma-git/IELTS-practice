import { computed, ref } from 'vue'
import { formatUiError } from '@/i18n/index.js'
import { getProfile, setProfileName } from '@/api/companion-client.js'
import { coachDisplayName, setCoachName } from '../coach-name.js'

// Shared by the nav label, the page and the settings row.
const profile = ref(null)
const loadError = ref('')
let inflight = null

export const coachName = computed(coachDisplayName)

function adopt(value) {
  profile.value = value
  setCoachName(value?.name)
}

export function loadCompanionProfile({ force = false } = {}) {
  if (inflight && !force) return inflight
  inflight = getProfile()
    .then((value) => { adopt(value); loadError.value = '' })
    .catch((error) => { loadError.value = formatUiError(error, 'companion.profile-failed') })
    .finally(() => { inflight = null })
  return inflight
}

export async function saveCompanionName(name) {
  adopt(await setProfileName(name))
}

export function useCompanionProfile() {
  return { profile, loadError, coachName, reload: () => loadCompanionProfile({ force: true }) }
}
