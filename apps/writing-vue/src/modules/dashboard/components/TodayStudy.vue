<template>
  <section class="card study" data-today-study>
    <header class="panel-header">
      <h3 class="study-title"><span class="study-dot" aria-hidden="true"></span>{{ t('checklist.study-title') }} <span class="study-count t-num">{{ progress.done }} / {{ progress.total }}</span></h3>
      <RouterLink class="btn btn-ghost btn-sm" :to="{ name: 'Checklist' }" data-dashboard-link="checklist">{{ t('checklist.study-open') }} <DoodleIcon name="right" /></RouterLink>
    </header>
    <div class="meter" aria-hidden="true"><span :style="{ width: `${progress.done / (progress.total || 1) * 100}%` }"></span></div>
    <QuickAdd view="today" />
    <p v-if="store.error" class="inline-message inline-message-error" role="alert">{{ store.error }} <button type="button" class="btn btn-ghost btn-sm" @click="store.load">{{ t('checklist.retry') }}</button></p>
    <div v-if="groups.length" class="tasks"><TaskGroups :groups="groups" @select="open" /></div>
    <p v-else-if="!store.error" class="empty">{{ t(store.loaded ? 'checklist.study-empty' : 'checklist.loading') }}</p>
    <footer>
      <span>{{ status }}</span>
      <RouterLink to="/history?study=1">{{ t('checklist.study-history') }} →</RouterLink>
    </footer>
  </section>
</template>

<script setup>
import { computed } from 'vue'
import { useRouter } from 'vue-router'
import { t } from '@/i18n/index.js'
import DoodleIcon from '@/components/DoodleIcon.vue'
import { buildGroups, dayProgress } from '@/modules/checklist/checklistCore.js'
import { useChecklist } from '@/modules/checklist/useChecklist.js'
import QuickAdd from '@/modules/checklist/components/QuickAdd.vue'
import TaskGroups from '@/modules/checklist/components/TaskGroups.vue'

const router = useRouter()
const store = useChecklist({ live: true })
const groups = computed(() => buildGroups(store.tasks, 'today', store.today))
const progress = computed(() => dayProgress(store.tasks, store.today))
const status = computed(() => {
  const { done, total, minutes } = progress.value
  if (minutes) return t('checklist.study-left', { count: minutes })
  return t(total && done === total ? 'checklist.study-done' : 'checklist.study-start')
})

function open(id) {
  router.push({ name: 'Checklist', query: { view: 'today', task: id } }).catch(() => {})
}
</script>

<style scoped>
.study { min-width: 0; display: flex; flex-direction: column; gap: 12px; }
.study :is(.panel-header, h3, p) { margin: 0; }
.study-title { display: inline-flex; align-items: center; gap: 9px; font-family: var(--anth-font-sans); font-size: 20px; font-weight: 800; letter-spacing: -0.02em; }
.study-dot { width: 11px; height: 11px; border: 1.5px solid var(--border-ink); border-radius: 50%; background: var(--accent-mustard); flex: none; }
.study-count { padding: 2px 9px; border: 1.5px solid var(--border-ink); border-radius: 999px; background: var(--wash-mustard); font-size: 12px; font-weight: 800; line-height: 1.3; }
.meter { flex: none; height: 10px; overflow: hidden; border: 1.5px solid var(--border-ink); border-radius: 999px; background: var(--bg-surface-muted, #e7e3dc); }
.meter span { display: block; height: 100%; background: var(--accent-cobalt); }
.tasks { max-height: 320px; overflow: auto; overscroll-behavior: contain; }
.empty { padding: 18px 16px; border: 1.5px dashed var(--anth-field-border); border-radius: 14px; background: var(--wash-stone); line-height: 1.65; }
.empty, footer { color: var(--anth-ink-muted); font-size: 13px; font-weight: 500; }
footer { display: flex; justify-content: space-between; gap: 8px; margin-top: auto; }
footer a { color: var(--accent-cobalt); }
</style>
