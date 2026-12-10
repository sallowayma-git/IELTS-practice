import { t, formatUiError } from '@/i18n/index.js'
import { computed, ref } from 'vue'
import {
  activatePromptProfile,
  createPromptProfile,
  deletePromptProfile,
  getPromptItem,
  getPromptProfilesState,
  listPromptPoints,
  renamePromptProfile,
  savePromptItem
} from '@/api/prompt-profiles-repository.js'


// Shared by the AI card (snapshot name) and the manager dialog.
const points = ref([])
const state = ref({ activeId: null, profiles: [] })
const loading = ref(false)
const loadError = ref('')

export const profileLabel = (profile) => profile?.name || t('settings.untitled-snapshot')

const activeProfile = computed(() => state.value.profiles.find((profile) => profile.id === state.value.activeId) || null)
const customizedIds = computed(() => new Set(activeProfile.value?.customizedPoints || []))

/** Points grouped for display, in catalogue order: [{ group, groupLabel, points }]. */
const groups = computed(() => {
  const byGroup = new Map()
  for (const point of points.value) {
    if (!byGroup.has(point.group)) {
      byGroup.set(point.group, { group: point.group, groupLabel: t(`promptCatalog.group.${point.group}`), points: [] })
    }
    byGroup.get(point.group).points.push({
      ...point,
      label: t(`promptCatalog.point.${point.pointId}.label`),
      description: t(`promptCatalog.point.${point.pointId}.description`)
    })
  }
  return [...byGroup.values()]
})

async function load() {
  loading.value = true
  loadError.value = ''
  try {
    const [nextPoints, nextState] = await Promise.all([listPromptPoints(), getPromptProfilesState()])
    points.value = nextPoints
    state.value = nextState
  } catch (error) {
    loadError.value = t('settings.could-not-read-custom-instructions') + ' ' + formatUiError(error)
  } finally {
    loading.value = false
  }
}

async function mutate(command) {
  state.value = await command()
}

export function usePromptProfiles() {
  return {
    points,
    state,
    loading,
    loadError,
    activeProfile,
    customizedIds,
    groups,
    load,
    readBody: async (pointId) => (await getPromptItem(pointId))?.body || '',
    saveBody: (pointId, body) => mutate(() => savePromptItem(pointId, body)),
    create: (name) => mutate(() => createPromptProfile(name)),
    activate: (id) => mutate(() => activatePromptProfile(id)),
    rename: (id, name) => mutate(() => renamePromptProfile(id, name)),
    remove: (id) => mutate(() => deletePromptProfile(id))
  }
}
