<template>
  <Teleport to="body">
    <TaskMenu v-if="store.menu" :key="`${store.menu.task.id}:${store.menu.x}:${store.menu.y}`" :menu="store.menu" />
    <div v-if="store.removal" class="atlas-paper cl-toast-layer">
      <div class="cl-toast" role="status" data-checklist-toast>
        <span>{{ t('checklist.deleted', { title: store.removal.title }) }}</span>
        <button type="button" @click="store.undoRemove">{{ t('checklist.undo') }}</button>
      </div>
    </div>
  </Teleport>
</template>

<script setup>
// The right-click menu and the undo notice, shared by every page that lists tasks.
import { onBeforeUnmount, onMounted } from 'vue'
import { t } from '@/i18n/index.js'
import { useChecklist } from '../useChecklist.js'
import TaskMenu from './TaskMenu.vue'
import '../checklist.css'

const store = useChecklist()
onMounted(() => window.addEventListener('pagehide', store.commitRemoval))
onBeforeUnmount(() => window.removeEventListener('pagehide', store.commitRemoval))
</script>
