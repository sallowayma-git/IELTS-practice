<template>
  <section class="card idictation-training" aria-labelledby="idictation-training-title">
    <header><h2 id="idictation-training-title">{{ t('providers.idictation.idictation-2') }} {{ title }}</h2><button class="btn btn-ghost" type="button" :disabled="busy" @click="close">{{ t('providers.idictation.close') }}</button></header>
    <p v-if="error" role="alert">{{ error }}</p>
    <p v-if="!prompt && busy" role="status">{{ t('providers.idictation.loading-the-chapter-and-your-idictation-progress') }}</p>
    <template v-if="prompt">
      <p class="section-meta">{{ modeNames[prompt.mode] }} {{ t('providers.idictation.completed') }} {{ prompt.completed }} / {{ prompt.total }} {{ t('providers.idictation.remaining') }} {{ prompt.remaining }} {{ t('providers.idictation.attempts') }}</p>
      <p v-if="feedback" role="status" class="feedback">{{ feedback.correct ? t('providers.idictation.correct') : t('providers.idictation.incorrect-this-time') }} · {{ feedback.word }}<br>{{ feedback.definition }}</p>
      <template v-if="feedback">
        <button class="btn btn-primary" type="button" :disabled="busy || failed" @click="next">{{ feedback.next.remaining ? t('providers.idictation.continue') : t('providers.idictation.view-chapter-status') }}</button>
      </template>
      <template v-else-if="prompt.remaining">
        <p v-if="prompt.word" class="training-word heading-serif">{{ prompt.word }}</p>
        <p v-if="prompt.definition" class="training-definition">{{ prompt.definition }}</p>
        <div v-if="prompt.mode !== 3" class="actions">
          <button class="btn btn-secondary" type="button" :disabled="busy || audioBusy || failed || !prompt.hasAudio" @click="play(false)">{{ audioBusy ? t('providers.idictation.loading-audio') : t('providers.idictation.play-word-audio') }}</button>
          <button v-if="prompt.hasSentenceAudio" class="btn btn-secondary" type="button" :disabled="busy || audioBusy || failed" @click="play(true)">{{ t('providers.idictation.play-source-sentence') }}</button>
          <span v-if="!prompt.hasAudio" role="status">{{ t('providers.idictation.this-audio-is-unavailable') }}</span>
        </div>
        <form v-if="prompt.mode === 1 || prompt.mode === 3" @submit.prevent="submit(null)">
          <input ref="input" v-model="typed" class="input" type="text" autocomplete="off" autocapitalize="off" spellcheck="false" :aria-label="t('providers.idictation.idictation-spelling')" :disabled="busy || failed" />
          <button class="btn btn-primary" type="submit" :disabled="busy || audioBusy || failed">{{ busy ? t('providers.idictation.submitting') : t('providers.idictation.confirm') }}</button>
        </form>
        <div v-else class="choices" role="group" :aria-label="t('providers.idictation.choose-the-definition')">
          <p v-if="!prompt.options.length">{{ t('providers.idictation.idictation-provides-no-options-for-this-word') }}</p>
          <button v-for="(option,index) in prompt.options" :key="index" class="btn btn-secondary" type="button" :disabled="busy || audioBusy || failed" @click="submit(index)">{{ option.label }}</button>
          <button v-if="prompt.options.length" class="btn btn-ghost" type="button" :disabled="busy || audioBusy || failed" @click="submit(null)">{{ t('providers.idictation.i-don-t-know') }}</button>
          <button v-else class="btn btn-secondary" type="button" :disabled="busy || audioBusy || failed" @click="submit(null,true)">{{ t('providers.idictation.skip-this-word') }}</button>
        </div>
      </template>
      <template v-else>
        <p v-if="!finished">{{ t('providers.idictation.all-words-in-this-chapter-have-answers') }}</p>
        <button v-if="!finished" class="btn btn-primary" type="button" :disabled="busy || failed" @click="finish">{{ t('providers.idictation.finish-chapter-and-view-results') }}</button>
        <p v-if="finished" role="status">{{ t('providers.idictation.chapter-completion-confirmed-by-idictation') }}{{ finished.accuracy != null ? t('providers.idictation.idictation-accuracy', { p0: (finished.accuracy) }) : '' }}</p>
      </template>
      <p class="section-meta">{{ t('providers.idictation.answers-are-saved-to-idictation-your-local') }}</p>
    </template>
  </section>
</template>
<script setup>
import { t } from '../../apps/writing-vue/src/i18n/index.js'
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { idictation } from '@/api/idictation.js'
const props=defineProps({bookId:{type:String,required:true},unitId:{type:String,required:true},title:{type:String,default:''},mode:{type:Number,required:true},resume:{type:Boolean,default:true}})
const emit=defineEmits(['close'])
const prompt=ref(null),typed=ref(''),busy=ref(false),audioBusy=ref(false),error=ref(''),feedback=ref(null),finished=ref(null),failed=ref(false),input=ref(null)
const modeNames = computed(() => ({1:t('providers.idictation.dictation'),2:t('providers.idictation.listen-and-choose-the-meaning'),3:t('providers.idictation.spell-from-memory'),4:t('providers.idictation.read-and-choose-the-meaning')}))
let alive=true
let closedSession=''
const message=e=>e?.message||String(e)
async function play(sentence){
  if(busy.value||audioBusy.value||failed.value)return
  audioBusy.value=true;error.value=''
  try{await idictation.trainingAudio(prompt.value.sessionId,prompt.value.promptId,sentence)}
  catch(e){if(alive)error.value=message(e)}finally{if(alive)audioBusy.value=false}
}
async function submit(choice,skipMissing=false){
  if(busy.value||audioBusy.value||failed.value||feedback.value)return
  busy.value=true;error.value=''
  try{const result=await idictation.trainingAnswer(prompt.value.sessionId,prompt.value.promptId,typed.value,choice,skipMissing);if(alive)feedback.value=result}
  catch(e){if(alive){failed.value=true;error.value=message(e)}}finally{if(alive)busy.value=false}
}
function next(){prompt.value=feedback.value.next;feedback.value=null;typed.value='';void nextTick(()=>input.value?.focus())}
async function finish(){
  if(busy.value||failed.value)return
  busy.value=true;error.value=''
  try{const result=await idictation.trainingFinish(prompt.value.sessionId,prompt.value.promptId);if(alive)finished.value=result}
  catch(e){if(alive){failed.value=true;error.value=message(e)}}finally{if(alive)busy.value=false}
}
async function close(){
  if(busy.value)return
  busy.value=true
  try{if(prompt.value){await idictation.trainingClose(prompt.value.sessionId);closedSession=prompt.value.sessionId}emit('close')}
  catch(e){error.value=message(e)}finally{busy.value=false}
}
onMounted(async()=>{
  busy.value=true
  try{
    const result=await idictation.trainingStart(props.bookId,props.unitId,props.mode,props.resume)
    if(!alive){await idictation.trainingClose(result.sessionId);return}
    prompt.value=result;await nextTick();input.value?.focus()
  }catch(e){if(alive)error.value=message(e)}finally{if(alive)busy.value=false}
})
onBeforeUnmount(()=>{alive=false;if(prompt.value&&closedSession!==prompt.value.sessionId)void idictation.trainingClose(prompt.value.sessionId).catch(()=>{})})
</script>
<style scoped>
.idictation-training{display:grid;gap:1rem;max-width:720px;width:100%;margin:auto;padding:1.5rem}.idictation-training header,.actions,form{display:flex;align-items:center;justify-content:space-between;gap:.8rem;flex-wrap:wrap}.idictation-training h2{margin:0}.training-word{font-size:2.2rem;text-align:center}.training-definition,.feedback{white-space:pre-wrap}.choices{display:grid;gap:.6rem}.choices button{white-space:normal;justify-content:flex-start;text-align:left}form input{flex:1;min-width:180px}
</style>
