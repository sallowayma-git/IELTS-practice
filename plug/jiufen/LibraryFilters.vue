<template>
  <div class="library-filters" :aria-label="t('providers.jiufen.library-filters')">
    <label v-if="showSource">{{ t('providers.jiufen.source') }} <select v-model="source" class="select" :aria-label="t('providers.jiufen.source')"><option value="all">{{ t('providers.jiufen.all-sources') }}</option><option value="local">{{ t('providers.jiufen.local-library') }}</option><option value="jiufen">{{ t('providers.jiufen.name') }}</option><option v-for="item in extraSources" :key="item.value" :value="item.value">{{ item.label }}</option></select></label>
    <div class="segmented" :aria-label="t('providers.jiufen.part-filter')"><button v-for="v in ['all', ...parts]" :key="v" class="segmented-item" :class="{active:part===v}" type="button" :aria-pressed="part===v" :data-library-part="v" @click="part=v">{{ v==='all' ? t('history.all') : v }}</button></div>
  </div>
  <p v-if="syncing || libraryError" class="library-filters__status" role="status">{{ syncing ? t('providers.jiufen.syncing') : formatUiError(libraryError, 'providers.jiufen.library-unavailable') }} <button v-if="libraryError && !syncing" type="button" class="btn btn-text" @click="syncLibrary">{{ t('history.retry') }}</button></p>
</template>
<script setup>
import { formatUiError, t } from '@/i18n/index.js'
import {syncLibrary,syncing,libraryError} from './library.js'
defineProps({showSource:{type:Boolean,default:true},parts:{type:Array,required:true},extraSources:{type:Array,default:()=>[]}})
const source=defineModel('source',{required:true}),part=defineModel('part',{required:true})
</script>
<style scoped>
.library-filters {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--anth-space-2) var(--anth-space-3);
  min-width: 0;
}
.library-filters label {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  white-space: nowrap;
  font-size: var(--anth-text-small-size);
  font-weight: 700;
  color: var(--ink-secondary);
}
.library-filters label .select {
  appearance: none;
  -webkit-appearance: none;
  width: auto;
  min-width: 120px;
  height: 34px;
  padding: 0 34px 0 14px;
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: var(--radius-pill);
  background-color: var(--bg-surface-raised);
  font-size: var(--anth-text-small-size);
  font-weight: 600;
}
.library-filters__status { flex-basis: 100%; margin: 0; }
</style>
