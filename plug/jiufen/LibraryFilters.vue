<template>
  <p v-if="syncing || libraryError" class="library-filters__status" role="status">{{ syncing ? t('providers.jiufen.syncing') : formatUiError(libraryError, 'providers.jiufen.library-unavailable') }} <button v-if="libraryError && !syncing" type="button" class="btn btn-text" @click="syncLibrary">{{ t('history.retry') }}</button></p>
</template>
<script setup>
import { formatUiError, t } from '@/i18n/index.js'
import {syncLibrary,syncing,libraryError} from './library.js'
</script>
<style scoped>
.library-filters__status { margin: 0; }
</style>
