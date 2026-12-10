<template>
  <div class="runified listening-exam article-material" data-idictation-material>
    <UnifiedExamHeader :title="title" :subtitle="t('providers.idictation.intensive-listening-material')" :show-timer="false" :instruction="t('providers.idictation.sentence-playback-and-translation')">
      <template #heading><h1 class="listening-exam__title">{{ title }}</h1></template>
      <template #controls><router-link class="listening-exam__back" :to="{name:'ListeningLibrary'}">{{ t('providers.idictation.back-to-the-listening-bank') }}</router-link></template>
    </UnifiedExamHeader>
    <main class="listening-exam__workspace">
      <p v-if="loading" role="status">{{ t('providers.idictation.loading-intensive-listening-material') }}</p>
      <section v-else-if="loadError" class="listening-state" role="alert"><p>{{ loadError }}</p><button type="button" class="btn btn-secondary" @click="load">{{ t('providers.idictation.retry') }}</button></section>
      <template v-else-if="payload">
        <nav v-if="collection" class="listening-audio" :aria-label="t('providers.idictation.listening-favourites-pagination')">
          <button class="btn btn-secondary" type="button" :disabled="changingPage || collection.page <= 1" @click="changePage(collection.page - 1)">{{ t('providers.idictation.previous') }}</button>
          <span>{{ t('providers.idictation.page') }} {{ collection.page }} / {{ collection.pages }} {{ t('providers.idictation.message') }} {{ collection.total }} {{ t('providers.idictation.favourites') }}</span>
          <button class="btn btn-secondary" type="button" :disabled="changingPage || collection.page >= collection.pages" @click="changePage(collection.page + 1)">{{ t('providers.idictation.next') }}</button>
          <p v-if="pageError" role="alert">{{ pageError }}</p>
        </nav>
        <section class="listening-audio" :aria-label="t('providers.idictation.intensive-listening-playback-controls')">
          <button class="listening-audio__play" type="button" :disabled="busy||!state" :aria-label="state?.playing?t('providers.idictation.pause-recording'):t('providers.idictation.resume-playback')" @click="toggleCurrent">{{ state?.playing?'Ⅱ':'▶' }}</button>
          <span class="listening-audio__time">{{ formatTime(state?.currentTime) }} / {{ formatTime(state?.duration) }}</span>
          <input class="listening-audio__seek" type="range" :min="state?.start||0" :max="state?.end||state?.duration||1" step="0.1" :value="state?.currentTime||0" :disabled="busy||!state?.duration" :aria-label="t('providers.idictation.intensive-listening-playback-progress')" @change="seek($event.target.value)">
          <label>{{ t('providers.idictation.speed') }} <select class="select" :value="rate" :disabled="busy" :aria-label="t('providers.idictation.intensive-listening-playback-speed')" @change="changeRate($event.target.value)"><option v-for="speed in [.6,.8,1,1.2,1.5,2]" :key="speed" :value="speed">{{ speed }}×</option></select></label>
          <label v-if="!collection">{{ t('providers.idictation.practice-mode') }}
            <select v-model="mode" class="select" :aria-label="t('providers.idictation.intensive-listening-practice-mode')" :disabled="busy || Boolean(markingSentence)" @change="changeMode">
              <option value="transcript">{{ t('providers.idictation.browse-transcript') }}</option>
              <option value="continuous">{{ t('providers.idictation.continuous-playback') }}</option>
              <option value="sentence">{{ t('providers.idictation.full-sentence-dictation') }}</option>
              <option value="cloze">{{ t('providers.idictation.gap-dictation') }}</option>
              <option v-if="payload.articleMarking" value="mark">{{ t('providers.idictation.listen-and-mark') }}</option>
            </select>
          </label>
          <label v-if="mode === 'transcript' || mode === 'continuous'" class="listening-transcript__toggle"><input v-model="showTranslation" type="checkbox">{{ t('providers.idictation.sentence-translations') }}</label>
          <template v-if="mode === 'continuous'">
            <label>{{ t('providers.idictation.repetitions') }}
              <select v-model.number="repetitions" class="select" :disabled="Boolean(sequence)">
                <option :value="1">{{ t('providers.idictation.once') }}</option><option :value="2">{{ t('providers.idictation.twice') }}</option><option :value="3">{{ t('providers.idictation.three-times') }}</option><option :value="0">{{ t('providers.idictation.loop') }}</option>
              </select>
            </label>
            <button v-if="sequence" class="btn btn-secondary" type="button" :disabled="busy" @click="stopSequence">{{ t('providers.idictation.stop-continuous-playback') }}</button>
            <p v-else-if="sequenceFinished" role="status">{{ t('providers.idictation.continuous-playback-complete') }}</p>
          </template>
          <p v-if="busy||state?.buffering" role="status">{{ t('providers.idictation.loading-audio-from-idictation') }}</p>
          <p v-if="error||state?.error" role="alert">{{ error||state.error }}</p>
        </section>
        <ArticleDictation v-if="(mode === 'sentence' || mode === 'cloze') && playbackId" :mode="mode" :sentences="sentences"
          :session-id="playbackId" :audio-busy="busy" :saved="savedDictation"
          @play="play" @change-sentence="pausePlaying" @saved="(id, result) => savedDictation.states[id] = result" />
        <section v-else id="left" class="listening-exam__pane listening-transcript" data-study-transcript :aria-label="mode === 'mark' ? t('providers.idictation.listen-and-mark') : t('providers.idictation.intensive-listening-transcript')">
          <div class="listening-exam__pane-body" tabindex="0">
            <p v-if="collection && !sentences.length" class="article-material__notice" role="status">
              {{ collection.total ? t('providers.idictation.there-are-no-available-favourite-sentences-on') : t('providers.idictation.there-are-no-listening-favourites-in-idictation') }}
            </p>
            <p v-else class="article-material__notice">{{ sentences.length }} {{ t('providers.idictation.sentences') }} {{ mode === 'continuous' ? t('providers.idictation.choose-a-sentence-to-start-continuous-playback') : t('providers.idictation.click-play-next-to-a-sentence-to') }}</p>
            <p v-if="collection?.unavailable" class="article-material__notice">{{ t('providers.idictation.there-are') }} {{ collection.unavailable }} {{ t('providers.idictation.saved-sentences-on-this-page-whose-transcripts') }}</p>
            <div v-for="(sentence,index) in sentences" :key="sentence.id" :data-study-sentence="sentence.id" class="listening-transcript__sentence" :class="{'is-playing':state?.playing&&state.mediaId===sentence.audio?.mediaId}">
              <button class="listening-transcript__play" type="button" :disabled="busy||!sentence.audio" :aria-label="t('providers.idictation.play-sentence-2', { p0: (index+1) })" @click="playSentence(sentence.audio.mediaId)"><span aria-hidden="true">▶</span>{{ index+1 }}</button>
              <div class="listening-transcript__text">
                <template v-if="mode === 'mark'">
                  <div class="article-mark-controls" role="group" :aria-label="t('providers.idictation.comprehension-rating-for-sentence', { p0: (index + 1) })">
                    <button v-for="(label, choiceIndex) in markLabels" :key="label" class="btn btn-secondary"
                      type="button" :disabled="!sentence.audio || busy || Boolean(markingSentence)"
                      :aria-pressed="markStates[sentence.id]?.choice === choiceIndex + 1"
                      @click="mark(sentence.id, choiceIndex + 1)">{{ label }}</button>
                    <span v-if="markingSentence === sentence.id" role="status">{{ t('providers.idictation.saving') }}</span>
                    <span v-else-if="markStates[sentence.id]?.collected">{{ t('providers.idictation.saved') }}</span>
                  </div>
                  <p v-if="markError?.id === sentence.id" role="alert">{{ markError.message }}</p>
                  <template v-if="markStates[sentence.id]?.choice">
                    <span>{{ sentence.text }}</span>
                    <p v-if="sentence.translation" class="listening-transcript__translation">{{ sentence.translation }}</p>
                  </template>
                </template>
                <template v-else>
                  <span>{{ sentence.text }}</span>
                  <p v-if="showTranslation&&sentence.translation" class="listening-transcript__translation">{{ sentence.translation }}</p>
                </template>
              </div>
            </div>
          </div>
        </section>
      </template>
    </main>
  </div>
</template>
<script setup>
import { t } from '../../apps/writing-vue/src/i18n/index.js'
import '@/modules/reading-unified/styles/unified.css'
import '@/modules/practice-reading/styles/host-extras.css'
import {computed,ref,watch,onMounted,onBeforeUnmount} from 'vue'
import { useRouter } from 'vue-router'
import UnifiedExamHeader from '@/modules/reading-unified/components/UnifiedExamHeader.vue'
import {idictation} from '@/api/idictation.js'
import {useArticlePlayback} from './useArticlePlayback.js'
import ArticleDictation from './ArticleDictation.vue'
const props=defineProps({assetId:{type:String,required:true}})
const router = useRouter()
const payload=ref(null),loading=ref(true),loadError=ref(''),showTranslation=ref(false)
const mode = ref('transcript'), playbackId = ref('')
const repetitions = ref(1), sequence = ref(null), sequenceFinished = ref(false)
const markLabels = computed(() => [t('providers.idictation.understood'), t('providers.idictation.partly-understood'), t('providers.idictation.did-not-understand')])
const markStates = ref({}), markingSentence = ref(''), markError = ref(null)
const savedDictation = ref(null)
const changingPage = ref(false)
const pageError = ref('')
const collection = computed(() => payload.value?.collectionPage)
const {state,error,busy,rate,attach,close,play,toggle,seek,changeRate}=useArticlePlayback()
const pausePlaying = () => { if (state.value?.playing) void toggle() }
const title=computed(()=>payload.value?.meta?.title||t('providers.idictation.idictation-intensive-listening'))
const sentences=computed(()=>payload.value?.studyMaterial?.parts?.flatMap(part=>part.paragraphs.flatMap(p=>p.sentences))||[])
const mediaIds = computed(() => sentences.value.flatMap(row => row.audio ? [row.audio.mediaId] : []))

function playSentence(mediaId) {
  if (mode.value === 'continuous') {
    sequence.value = { mediaId, rounds: 0 }
    sequenceFinished.value = false
  }
  return play(mediaId)
}

function toggleCurrent() {
  if (mode.value === 'continuous' && !sequence.value && state.value?.ended) {
    return playSentence(state.value.mediaId)
  }
  return toggle()
}

function stopSequence() {
  sequence.value = null
  pausePlaying()
}

function changeMode() {
  stopSequence()
  sequenceFinished.value = false
}

watch([() => state.value?.mediaId, () => state.value?.ended, () => state.value?.error, error, busy],
  ([mediaId, ended, mediaError, playError, loadingAudio]) => {
    const current = sequence.value
    if (!current || loadingAudio) return
    if (mediaError || playError) { sequence.value = null; return }
    if (!ended || mediaId !== current.mediaId) return
    const next = mediaIds.value[mediaIds.value.indexOf(mediaId) + 1]
    const rounds = current.rounds + (next ? 0 : 1)
    if (!next && repetitions.value !== 0 && rounds >= repetitions.value) {
      sequence.value = null
      sequenceFinished.value = true
      return
    }
    const nextId = next || mediaIds.value[0]
    sequence.value = { mediaId: nextId, rounds }
    void play(nextId)
  })

function onVisibilityChange() {
  if (document.hidden) sequence.value = null
}
let alive=true,generation=0
const formatTime=value=>{const n=Math.max(0,Math.floor(Number(value)||0));return `${Math.floor(n/60)}:${String(n%60).padStart(2,'0')}`}
async function load(){const current=++generation;loading.value=true;loadError.value='';await close()
  try{const result=await idictation.articlePayload(props.assetId)
    if(!alive||current!==generation){await idictation.articleAudio(result.sessionId,'close');return}
    if(result.payload?.practiceKind!=='material'||result.payload?.materialKind!=='article'){
      await idictation.articleAudio(result.sessionId,'close');throw new Error(t('providers.idictation.this-is-the-wrong-type-of-intensive'))
    }
    await attach(result.sessionId)
    if(alive&&current===generation){
      payload.value=result.payload;playbackId.value=result.sessionId
      markStates.value = result.payload.articleMarking?.states || {}
      savedDictation.value = result.payload.articleDictation || null
    }
  }catch(e){if(alive&&current===generation)loadError.value=e?.message||String(e)}finally{if(alive&&current===generation)loading.value=false}
}
async function mark(id, choice) {
  if (markingSentence.value || !playbackId.value) return
  markingSentence.value = id
  markError.value = null
  try {
    const result = await idictation.articleMark(playbackId.value, id, choice)
    if (alive) markStates.value[id] = result
  } catch (error) {
    if (alive) markError.value = { id, message: error?.message || String(error) }
  } finally {
    if (alive) markingSentence.value = ''
  }
}
async function changePage(page) {
  if (changingPage.value) return
  changingPage.value = true
  pageError.value = ''
  try {
    const assetId = await idictation.articleCollections(page)
    if (alive) await router.replace({ name: 'PracticeListening', params: { assetId } })
  } catch (failure) {
    if (alive) pageError.value = failure?.message || String(failure)
  } finally {
    if (alive) changingPage.value = false
  }
}
onMounted(() => {
  document.addEventListener('visibilitychange', onVisibilityChange)
  void load()
})
onBeforeUnmount(() => {
  document.removeEventListener('visibilitychange', onVisibilityChange)
  alive = false
  generation++
})
</script>
<style src="../../apps/writing-vue/src/modules/practice-listening/styles/listening.css"></style>
<style scoped>.article-material{grid-template-rows:var(--header-height) auto minmax(0,1fr)!important}.article-material__notice{color:var(--muted-ink);margin-bottom:1rem}.listening-transcript__play:disabled{opacity:.4}.listening-audio select{padding:.2rem}.listening-transcript__text{white-space:pre-wrap}</style>
<style scoped>
.article-mark-controls { display: flex; flex-wrap: wrap; align-items: center; gap: .65rem; }
.article-mark-controls button { padding: .3rem .65rem; border: 1px solid currentColor; border-radius: .25rem; }
.article-mark-controls button[aria-pressed="true"] { font-weight: 700; text-decoration: underline; }
</style>
