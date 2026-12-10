<template>
  <div class="library-filters" :aria-label="t('providers.jiufen.library-filters')">
    <label>{{ t('providers.jiufen.source') }} <select v-model="source" class="select" :aria-label="t('providers.jiufen.source')"><option value="all">{{ t('providers.jiufen.all-sources') }}</option><option value="local">{{ t('providers.jiufen.local-library') }}</option><option value="jiufen">{{ t('providers.jiufen.name') }}</option><option v-for="item in extraSources" :key="item.value" :value="item.value">{{ item.label }}</option></select></label>
    <div class="segmented" :aria-label="t('providers.jiufen.part-filter')"><button v-for="v in ['all', ...parts]" :key="v" class="segmented-item" :class="{active:part===v}" type="button" :aria-pressed="part===v" :data-library-part="v" @click="part=v">{{ v==='all' ? t('history.all') : v }}</button></div>
  </div>
  <p v-if="syncing || libraryError" role="status">{{ syncing ? t('providers.jiufen.syncing') : formatUiError(libraryError, 'providers.jiufen.library-unavailable') }} <button v-if="libraryError && !syncing" type="button" class="btn btn-text" @click="syncLibrary">{{ t('history.retry') }}</button></p>
</template>
<script setup>
import { formatUiError, t } from '@/i18n/index.js'
import {syncLibrary,syncing,libraryError} from './library.js'
defineProps({parts:{type:Array,required:true},extraSources:{type:Array,default:()=>[]}})
const source=defineModel('source',{required:true}),part=defineModel('part',{required:true})
</script>
<style scoped>.library-filters{display:flex;align-items:center;justify-content:flex-end;gap:1rem;flex-wrap:wrap;margin-left:auto}.library-filters label{display:flex;align-items:center;gap:.4rem;white-space:nowrap}</style>
