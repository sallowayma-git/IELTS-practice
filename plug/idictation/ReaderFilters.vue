<template>
  <div class="reader-filters" data-idictation-reader>
    <label>{{ t('providers.idictation.track') }} <select v-model="readerTrack" class="select" :disabled="readerBusy" @change="resetReaderLibrary"><option value="a">{{ t('providers.idictation.academic') }}</option><option value="g">{{ t('providers.idictation.general-training') }}</option></select></label>
    <label>{{ t('providers.idictation.book-2') }} <select v-model="readerBook" class="select" :disabled="readerBusy" @change="resetReaderLibrary"><option v-for="book in books" :key="book" :value="book">{{ t('providers.idictation.cambridge-ielts') }} {{ book }}</option></select></label>
    <button class="btn btn-secondary" type="button" :disabled="readerBusy" @click="loadReaderCatalog(1)">{{ readerBusy ? t('providers.idictation.loading') : t('providers.idictation.load-reading-catalogue') }}</button>
    <ReaderCollections />
    <template v-if="readerTotal > readerPageSize">
      <button class="btn btn-text" type="button" :disabled="readerBusy || readerPage <= 1" @click="loadReaderCatalog(readerPage - 1)">{{ t('providers.idictation.previous') }}</button>
      <span>{{ readerPage }} / {{ Math.ceil(readerTotal / readerPageSize) }}</span>
      <button class="btn btn-text" type="button" :disabled="readerBusy || readerPage * readerPageSize >= readerTotal" @click="loadReaderCatalog(readerPage + 1)">{{ t('providers.idictation.next') }}</button>
    </template>
    <p v-if="readerError" role="alert">{{ readerError }} <router-link :to="{name:'Settings'}">{{ t('providers.idictation.connect-your-account-in-settings') }}</router-link></p>
    <p v-else role="status">{{ t('providers.idictation.intensive-reading-includes-passages-and-sentence-translations') }}</p>
  </div>
</template>
<script setup>
import { t } from '../../apps/writing-vue/src/i18n/index.js'
import ReaderCollections from './ReaderCollections.vue'
import { readerBusy, readerError, readerTrack, readerBook, readerPage, readerTotal, readerPageSize, loadReaderCatalog, resetReaderLibrary } from './readerLibrary.js'
const books = Array.from({length:18}, (_, i) => 21 - i)
</script>
<style scoped>
.reader-filters{display:flex;gap:.6rem;align-items:center;flex-wrap:wrap;width:100%}.reader-filters label{display:flex;gap:.4rem;align-items:center}.reader-filters p{margin:0;flex-basis:100%}
</style>
