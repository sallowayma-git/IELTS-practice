<template>
  <li class="co-row" :class="{ 'is-active': active, 'is-menu': menuOpen }">
    <form v-if="mode === 'rename'" class="co-row__edit" @submit.prevent="commitRename">
      <input ref="renameField" v-model="draftTitle" class="input" maxlength="80" :aria-label="t('companion.rename')" @keydown.esc.stop="mode = 'view'" @blur="commitRename" />
    </form>
    <div v-else-if="mode === 'delete'" class="co-row__confirm" role="alertdialog" :aria-label="t('companion.delete-title')">
      <p>{{ t('companion.delete-body') }}</p>
      <div class="co-row__confirm-actions">
        <button class="btn btn-danger btn-sm" type="button" @click="confirmDelete">{{ t('companion.delete') }}</button>
        <button class="btn btn-secondary btn-sm" type="button" @click="mode = 'view'">{{ t('companion.cancel') }}</button>
      </div>
    </div>
    <template v-else>
      <button class="co-row__main" type="button" :aria-current="active ? 'true' : undefined" @click="$emit('open', thread.id)">
        <span v-if="thread.kind === 'practice'" class="co-dot" :class="`co-dot--${thread.source?.activity}`" aria-hidden="true"></span>
        <span class="co-row__body">
          <span class="co-row__title">
            <span v-if="thread.pinned" class="co-row__pin" aria-hidden="true">📌</span>{{ thread.title || t('companion.untitled') }}
          </span>
          <span v-if="thread.kind === 'practice' && thread.source" class="co-row__source">{{ thread.source.label }}</span>
          <span class="co-row__snippet">
            <template v-if="thread.matchSnippet">
              <template v-for="(part, index) in snippet" :key="index"><mark v-if="part.hit">{{ part.text }}</mark><template v-else>{{ part.text }}</template></template>
            </template>
            <template v-else>{{ thread.preview }}</template>
          </span>
        </span>
      </button>
      <div class="co-row__tools">
        <button class="co-row__more" type="button" :aria-label="t('companion.thread-menu')" aria-haspopup="menu" :aria-expanded="menuOpen" @click.stop="toggleMenu">⋯</button>
        <div v-if="menuOpen" class="co-menu" role="menu" @keydown.esc.stop="menuOpen = false">
          <button role="menuitem" type="button" @click="startRename">{{ t('companion.rename') }}</button>
          <button role="menuitem" type="button" @click="togglePin">{{ thread.pinned ? t('companion.unpin') : t('companion.pin') }}</button>
          <button role="menuitem" type="button" class="is-danger" @click="mode = 'delete'; menuOpen = false">{{ t('companion.delete') }}</button>
        </div>
      </div>
    </template>
  </li>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { t } from '@/i18n/index.js'
import { highlightParts } from '../highlight.js'

const props = defineProps({
  thread: { type: Object, required: true },
  active: { type: Boolean, default: false },
  query: { type: String, default: '' }
})
const emit = defineEmits(['open', 'rename', 'pin', 'remove'])

const mode = ref('view') // view | rename | delete
const menuOpen = ref(false)
const draftTitle = ref('')
const renameField = ref(null)
const snippet = computed(() => highlightParts(props.thread.matchSnippet, props.query))

const closeMenu = () => { menuOpen.value = false }
watch(menuOpen, (open) => {
  if (open) document.addEventListener('click', closeMenu, { once: true })
})
onBeforeUnmount(() => document.removeEventListener('click', closeMenu))

const toggleMenu = () => { menuOpen.value = !menuOpen.value }

async function startRename() {
  menuOpen.value = false
  draftTitle.value = props.thread.title
  mode.value = 'rename'
  await nextTick()
  renameField.value?.select()
}

function commitRename() {
  if (mode.value !== 'rename') return
  mode.value = 'view'
  const title = draftTitle.value.trim()
  if (title && title !== props.thread.title) emit('rename', props.thread.id, title)
}

function togglePin() {
  menuOpen.value = false
  emit('pin', props.thread.id, !props.thread.pinned)
}

function confirmDelete() {
  mode.value = 'view'
  emit('remove', props.thread.id)
}
</script>
