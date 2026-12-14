<template>
  <div ref="root" class="more-menu">
    <button type="button" class="btn btn-secondary" aria-haspopup="menu" :aria-expanded="open" @click="open = !open">
      {{ t('vocabulary.more-menu') }}
    </button>
    <div v-if="open" class="more-menu__panel" role="menu" @keydown.esc.stop="open = false">
      <button v-for="item in items" :key="item.key" type="button" role="menuitem" class="more-menu__item"
        :disabled="item.disabled" @click="pick(item.key)">{{ item.label }}</button>
    </div>
  </div>
</template>

<script setup>
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { t } from '../../../i18n/index.js'

defineProps({ items: { type: Array, required: true } })
const emit = defineEmits(['pick'])
const open = ref(false)
const root = ref(null)

function pick(key) {
  open.value = false
  emit('pick', key)
}

const close = event => { if (!root.value?.contains(event.target)) open.value = false }
onMounted(() => document.addEventListener('pointerdown', close))
onBeforeUnmount(() => document.removeEventListener('pointerdown', close))
</script>

<style scoped>
.more-menu { position: relative; }
.more-menu__panel {
  position: absolute; z-index: 20; top: calc(100% + 4px); right: 0; display: grid; min-width: 11rem; padding: var(--anth-space-1);
  border: 1px solid var(--anth-rule); border-radius: var(--anth-radius-card);
  background: var(--anth-surface-raised); box-shadow: var(--anth-shadow-lg);
}
.more-menu__item {
  padding: var(--anth-space-2) var(--anth-space-3); border: 0; border-radius: 8px; background: none;
  color: inherit; font: inherit; text-align: start; cursor: pointer;
}
.more-menu__item:hover:not(:disabled), .more-menu__item:focus-visible { background: var(--anth-rule); }
.more-menu__item:disabled { opacity: .5; cursor: default; }
</style>
