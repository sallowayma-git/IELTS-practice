<template>
  <div class="article-filters" data-idictation-article>
    <button class="btn btn-secondary" type="button" :disabled="articleBusy" @click="loadArticleBooks">{{ articleBusy ? t('providers.idictation.loading') : t('providers.idictation.load-ielts-intensive-listening-books') }}</button>
    <button class="btn btn-secondary" type="button" :disabled="collectionsBusy" @click="openCollections">
      {{ collectionsBusy ? t('providers.idictation.loading-favourites') : t('providers.idictation.open-listening-favourites') }}
    </button>
    <label v-if="articleBooks.length">{{ t('providers.idictation.book-list') }} <select v-model="articleBook" class="select" :disabled="articleBusy" @change="loadArticleChapters"><option value="">{{ t('providers.idictation.choose-a-book') }}</option><option v-for="book in articleBooks" :key="book.id" :value="book.id" :disabled="!book.available">{{ book.title }}{{ book.available ? '' : t('providers.idictation.idictation-access-required') }}</option></select></label>
    <label>{{ t('providers.idictation.sentence-length') }} <select v-model="articleMode" class="select" :disabled="articleBusy"><option value="short">{{ t('providers.idictation.short-sentences') }}</option><option value="long">{{ t('providers.idictation.long-sentences') }}</option></select></label>
    <p v-if="articleError" role="alert">{{ articleError }} <router-link :to="{name:'Settings'}">{{ t('providers.idictation.connect-your-account-in-settings') }}</router-link></p>
    <p v-else role="status">{{ t('providers.idictation.connect-idictation-then-choose-a-chapter-to') }}</p>
    <p v-if="collectionsError" role="alert">{{ collectionsError }}</p>
  </div>
</template>
<script setup>
import { t } from '../../apps/writing-vue/src/i18n/index.js'
import { onBeforeUnmount, ref } from 'vue'
import { useRouter } from 'vue-router'
import { idictation } from '@/api/idictation.js'
import {articleBooks,articleBook,articleBusy,articleError,articleMode,loadArticleBooks,loadArticleChapters} from './articleLibrary.js'
const router = useRouter()
const collectionsBusy = ref(false)
const collectionsError = ref('')
let active = true

async function openCollections() {
  if (collectionsBusy.value) return
  collectionsBusy.value = true
  collectionsError.value = ''
  try {
    const assetId = await idictation.articleCollections(1)
    if (active) await router.push({ name: 'PracticeListening', params: { assetId } })
  } catch (failure) {
    if (active) collectionsError.value = failure?.message || String(failure)
  } finally {
    if (active) collectionsBusy.value = false
  }
}

onBeforeUnmount(() => { active = false })
</script>
<style scoped>.article-filters{display:flex;align-items:center;gap:.7rem;flex-wrap:wrap}.article-filters label{display:flex;align-items:center;gap:.4rem}.article-filters p{flex-basis:100%;margin:0}</style>
