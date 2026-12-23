<template>
  <form class="set-editor" @submit.prevent="save">
    <label class="field">
      <span>{{ t('sets.title-label') }}</span>
      <input ref="titleField" v-model="title" class="input" maxlength="80" required />
    </label>

    <div class="set-editor-columns">
      <section class="panel set-editor-column" :aria-label="t('sets.add-papers')">
        <h2>{{ t('sets.add-papers') }}</h2>
        <div class="segmented" role="group" :aria-label="t('sets.subject')">
          <button
            v-for="item in ACTIVITIES"
            :key="item"
            type="button"
            class="segmented-item"
            :class="{ active: activity === item }"
            :aria-pressed="activity === item ? 'true' : 'false'"
            @click="show(item)"
          >{{ t(ACTIVITY_KEYS[item]) }}</button>
        </div>
        <input v-model="query" class="input" type="search" :placeholder="t('sets.search')" :aria-label="t('sets.search')" @keydown.enter.prevent />
        <ul v-if="matches.length" class="list scroll-region set-editor-list">
          <li v-for="paper in matches" :key="paper.assetId" class="list-row">
            <span />
            <span class="list-row-main">
              <span class="list-row-title" :title="paper.title">{{ paper.title }}</span>
              <span class="list-row-meta">
                <span v-if="paper.category">{{ categoryLabel(paper) }}</span>
                <span v-if="paper.authored">{{ t('sets.my-question') }}</span>
                <span v-if="paper.audioMissing" class="tag tag-danger">{{ t('sets.audio-missing') }}</span>
              </span>
            </span>
            <button
              type="button"
              class="btn btn-secondary btn-sm"
              :disabled="isPicked(paper) || paper.audioMissing || picked.length >= MAX_MEMBERS"
              :aria-label="t('sets.add-named', { title: paper.title })"
              @click="picked.push(paper)"
            >{{ isPicked(paper) ? t('sets.added') : t('sets.add') }}</button>
          </li>
        </ul>
        <p v-if="!papers[activity]" class="section-meta">{{ t('sets.loading') }}</p>
        <p v-else-if="!matches.length" class="section-meta">{{ t('sets.no-match') }}</p>
      </section>

      <section class="panel set-editor-column" :aria-label="t('sets.in-this-set')">
        <h2>{{ t('sets.in-this-set') }}</h2>
        <p class="section-meta">{{ t('sets.count', { count: picked.length, max: MAX_MEMBERS }) }}</p>
        <ol v-if="picked.length" class="list scroll-region set-editor-list">
          <li v-for="(paper, index) in picked" :key="paper.assetId" class="list-row">
            <span class="t-num">{{ index + 1 }}</span>
            <span class="list-row-main">
              <span class="list-row-title" :title="paper.title">{{ paper.title }}</span>
              <span class="list-row-meta">
                <span>{{ t(ACTIVITY_KEYS[paper.activity]) }}</span>
                <span v-if="paper.missing" class="tag tag-danger">{{ t('sets.missing') }}</span>
                <span v-if="paper.audioMissing" class="tag tag-danger">{{ t('sets.audio-missing') }}</span>
              </span>
            </span>
            <span class="list-row-trail">
              <button type="button" class="btn btn-ghost btn-sm" :disabled="index === 0" :aria-label="t('sets.move-up', { title: paper.title })" @click="move(index, -1)">↑</button>
              <button type="button" class="btn btn-ghost btn-sm" :disabled="index === picked.length - 1" :aria-label="t('sets.move-down', { title: paper.title })" @click="move(index, 1)">↓</button>
              <button type="button" class="btn btn-danger-ghost btn-sm" :aria-label="t('sets.remove-named', { title: paper.title })" @click="picked.splice(index, 1)">{{ t('sets.remove') }}</button>
            </span>
          </li>
        </ol>
        <p v-if="hasMissing" class="inline-message inline-message-warning">{{ t('sets.replace-missing') }}</p>
        <p v-if="picked.some(paper => paper.audioMissing)" class="inline-message inline-message-warning">{{ t('sets.audio-help') }}</p>
      </section>
    </div>

    <p v-if="error" class="inline-message inline-message-error" role="alert">{{ error }}</p>
    <div class="set-editor-actions">
      <button type="button" class="btn btn-secondary" @click="$emit('close')">{{ t('sets.cancel') }}</button>
      <button type="submit" class="btn btn-primary" :disabled="!ready">{{ t('sets.save') }}</button>
    </div>
  </form>
</template>

<script setup>
import { computed, onMounted, reactive, ref } from 'vue'
import { t } from '@/i18n/index.js'
import { practiceSetsAction } from '@/api/authoring-repository.js'
import { getWritingCategoryLabel } from '@/utils/writing-categories.js'
import { ACTIVITIES, ACTIVITY_KEYS, MAX_MEMBERS, errorKey, moveEntry, searchPapers } from '../practiceSets.js'

const props = defineProps({ set: { type: Object, default: null } })
const emit = defineEmits(['close', 'saved'])

const titleField = ref(null)
const title = ref(props.set?.title || '')
const picked = ref((props.set?.items || []).map(item => ({ ...item })))
const activity = ref(ACTIVITIES[0])
const query = ref('')
const papers = reactive({})
const saving = ref(false)
const error = ref('')

const matches = computed(() => searchPapers(papers[activity.value] || [], query.value))
const hasMissing = computed(() => picked.value.some(paper => paper.missing))
const ready = computed(() => !saving.value && title.value.trim() && picked.value.length > 0)

const isPicked = paper => picked.value.some(other => other.assetId === paper.assetId)
const categoryLabel = paper => paper.activity === 'writing' ? getWritingCategoryLabel(paper.category) : paper.category
const move = (index, step) => { picked.value = moveEntry(picked.value, index, step) }

async function show(next) {
  activity.value = next
  if (papers[next]) return
  try {
    papers[next] = (await practiceSetsAction({ kind: 'candidates', activity: next })).items
  } catch (failure) {
    error.value = t(errorKey(failure.code))
  }
}

async function save() {
  if (!ready.value) return
  saving.value = true
  error.value = ''
  const { id } = props.set || {}
  try {
    await practiceSetsAction({
      kind: id ? 'update' : 'create',
      ...(id ? { id } : {}),
      title: title.value.trim(),
      assetIds: picked.value.map(paper => paper.assetId)
    })
    emit('saved')
  } catch (failure) {
    error.value = t(errorKey(failure.code))
  } finally {
    saving.value = false
  }
}

onMounted(() => {
  titleField.value.focus()
  void show(activity.value)
})
</script>

<style scoped>
.set-editor { display: flex; flex-direction: column; gap: var(--anth-space-4); }
.set-editor-columns { display: grid; grid-template-columns: repeat(auto-fit, minmax(360px, 1fr)); gap: var(--anth-space-4); }
.set-editor-column { display: flex; flex-direction: column; gap: var(--anth-space-3); min-width: 0; }
.set-editor-column h2 { margin: 0; }
.set-editor .set-editor-list { max-height: 44vh; margin: 0; padding: 0; list-style: none; overflow-y: auto; }
.set-editor-actions { display: flex; justify-content: flex-end; gap: var(--anth-space-2); }
</style>
