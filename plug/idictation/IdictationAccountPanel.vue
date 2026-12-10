<template>
  <div class="setting-row" data-idictation-account>
    <div class="setting-row__copy"><strong>{{ t('providers.idictation.idictation') }}</strong><span>{{ t('providers.idictation.connect-your-idictation-account-to-add-book') }}</span></div>
    <button class="btn btn-secondary" type="button" @click="dialog.showModal()">{{ t('providers.idictation.connect-and-sync') }}</button>
    <dialog ref="dialog" class="idictation-dialog" aria-labelledby="idictation-title">
      <header><h2 id="idictation-title">{{ t('providers.idictation.idictation-vocabulary-books') }}</h2><button class="btn btn-ghost" type="button" :aria-label="t('providers.idictation.close-idictation-sync')" @click="dialog.close()">×</button></header>
      <p class="field-help">{{ t('providers.idictation.connecting-loads-resources-in-the-background-the') }}</p>
      <div class="actions">
        <button class="btn btn-secondary" type="button" :disabled="busy" @click="openLogin">{{ t('providers.idictation.open-idictation-sign-in') }}</button>
        <button class="btn btn-primary" type="button" :disabled="busy" @click="connect">{{ checking ? t('providers.idictation.verifying-account') : t('providers.idictation.i-signed-in-connect-account') }}</button>
      </div>
      <template v-if="connected">
        <p>{{ t('providers.idictation.connected') }} {{ memberStatus || t('providers.idictation.subject-to-idictation-access') }}</p>
        <label>{{ t('providers.idictation.book-scope') }}<select v-model="scope" class="input" :disabled="busy" @change="loadBooks"><option value="mine">{{ t('providers.idictation.my-books') }}</option><option value="ielts">{{ t('providers.idictation.ielts-books') }}</option></select></label>
        <label>{{ t('providers.idictation.book') }}<select v-model="bookId" class="input" :disabled="busy" @change="loadChapters"><option value="">{{ t('providers.idictation.choose-a-book-2') }}</option><option v-for="book in books" :key="book.id" :value="book.id" :disabled="!book.available">{{ book.title }} · {{ book.wordCount }}{{ t('providers.idictation.words') }}{{ book.available ? '' : t('providers.idictation.idictation-access-required') }}</option></select></label>
        <label v-if="bookId">{{ t('providers.idictation.chapter') }}<select v-model="chapterId" class="input" :disabled="busy"><option value="">{{ t('providers.idictation.choose-a-chapter') }}</option><option v-for="chapter in chapters" :key="chapter.id" :value="chapter.id">{{ chapter.title }}</option></select></label>
        <div class="actions">
          <button class="btn btn-primary" type="button" :disabled="busy || !bookId || !chapterId" @click="sync">{{ busy ? t('providers.idictation.working') : t('providers.idictation.sync-this-chapter') }}</button>
          <button class="btn btn-secondary" type="button" :disabled="busy" @click="disconnect">{{ t('providers.idictation.disconnect') }}</button>
        </div>
      </template>
      <p v-if="error" role="alert">{{ error }}</p><p v-else-if="notice" role="status">{{ notice }}</p>
    </dialog>
  </div>
</template>
<script setup>
import { t } from '../../apps/writing-vue/src/i18n/index.js'
import { ref } from 'vue'
import { idictation } from '@/api/idictation.js'
import { resetReaderLibrary } from './readerLibrary.js'
import { resetArticleLibrary } from './articleLibrary.js'
import { resetReadingLibrary } from './readingLibrary.js'
import { resetListeningLibrary } from './listeningLibrary.js'
const dialog=ref(null),busy=ref(false),connected=ref(false),memberStatus=ref(''),error=ref(''),notice=ref('')
const checking=ref(false)
const scope=ref('mine'),books=ref([]),chapters=ref([]),bookId=ref(''),chapterId=ref('')
function resetLibraries() {
  resetReaderLibrary()
  resetArticleLibrary()
  resetReadingLibrary()
  resetListeningLibrary()
}
async function run(action) {
  if(busy.value)return
  busy.value=true;error.value='';notice.value=''
  try {await action()} catch(e){resetLibraries();connected.value=false;books.value=[];chapters.value=[];bookId.value='';chapterId.value='';error.value=e?.message||String(e)} finally{busy.value=false}
}
function openLogin(){return run(()=>idictation.openLogin())}
async function refreshBooks(){books.value=[];chapters.value=[];bookId.value='';chapterId.value='';books.value=await idictation.books(scope.value)}
function connect(){return run(async()=>{
  resetLibraries()
  connected.value=false
  checking.value=true
  try {
    const status=await idictation.connect()
    connected.value=status.connected
    memberStatus.value=status.memberStatus
  } finally {
    checking.value=false
  }
  try {await refreshBooks()}
  catch(e){error.value=t('providers.idictation.account-verified-could-not-load-the-book', { p0: (e?.message||String(e)) })}
})}
function loadBooks(){return run(refreshBooks)}
function loadChapters(){return run(async()=>{chapters.value=[];chapterId.value='';if(bookId.value)chapters.value=await idictation.chapters(bookId.value)})}
function sync(){return run(async()=>{const result=await idictation.syncChapter(bookId.value,chapterId.value);notice.value=t('providers.idictation.synced-entries-open-vocabulary-and-choose-this', { p0: (result.imported) })})}
function disconnect(){return run(async()=>{await idictation.disconnect();resetLibraries();connected.value=false;books.value=[];chapters.value=[];bookId.value='';chapterId.value='';notice.value=t('providers.idictation.sync-is-disconnected-synced-books-are-kept')})}
</script>
<style scoped>
.idictation-dialog{width:min(36rem,90vw);margin:auto;border:1px solid var(--anth-rule);border-radius:var(--anth-radius-card);background:var(--anth-surface);color:var(--anth-ink);padding:1.5rem;box-shadow:var(--anth-shadow-2)}
.idictation-dialog::backdrop{background:var(--anth-scrim)}
header,.actions{display:flex;align-items:center;gap:.6rem;flex-wrap:wrap}header{justify-content:space-between}label{display:grid;gap:.4rem;margin:1rem 0}select{max-width:100%;width:100%}.actions{margin:1rem 0}
</style>
