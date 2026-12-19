<template>
  <Teleport to="body">
    <TaskMenu v-if="store.menu" :key="`${store.menu.task.id}:${store.menu.x}:${store.menu.y}`" :menu="store.menu" />
    <div v-if="store.removal" :key="store.removal.token" class="atlas-paper cl-toast-layer">
      <div class="cl-toast" role="status" data-checklist-toast>
        <span>{{ t('checklist.deleted', { title: store.removal.title }) }}</span>
        <button type="button" :data-removal-token="store.removal.token"
          @click="store.undoRemove(Number($event.currentTarget.dataset.removalToken))">{{ t('checklist.undo') }}</button>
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
const settle = () => { void store.commitRemoval() }
onMounted(() => window.addEventListener('pagehide', settle))
onBeforeUnmount(() => window.removeEventListener('pagehide', settle))
</script>
