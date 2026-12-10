import assert from 'node:assert/strict'
import {test} from 'node:test'
import {readFileSync} from 'node:fs'
import {applyUiLocale,formatUiError,t,uiLocale} from '../../../apps/writing-vue/src/i18n/index.js'
const source=readFileSync(new URL('../../../plug/idictation/useArticlePlayback.js',import.meta.url),'utf8').replace(/^import[^\n]+\r?\n/gm,'').replace('export function','function')
function harness(api){let unmount,timer,hidden;const document={hidden:false,addEventListener:(_,fn)=>hidden=fn,removeEventListener:()=>{}}
  const deps={ref:value=>({value}),computed:read=>({get value(){return read()}}),onBeforeUnmount:fn=>unmount=fn,
    idictation:api,t,formatUiError,document,setTimeout:fn=>{timer=fn;return 1},clearTimeout:()=>{timer=null}}
  const playback=new Function(...Object.keys(deps),`${source};return useArticlePlayback()`)(...Object.values(deps))
  return {...playback,unmount:()=>unmount(),poll:()=>timer?.(),hide:()=>{document.hidden=true;hidden()}}
}
test('late play completion cannot restore a closed playback session',async()=>{
  let release;const calls=[]
  const h=harness({articleAudio:async(id,action)=>{calls.push([id,action]);if(action==='play')return new Promise(resolve=>release=resolve)}})
  await h.attach('a');const playing=h.play('m');await h.close();release({playing:true,mediaId:'m'});await playing
  assert.equal(h.state.value,null);assert.equal(h.busy.value,false);assert.deepEqual(calls,[['a','play'],['a','close']])
})
test('old poll cannot overwrite a newer media control result',async()=>{
  let release
  const h=harness({articleAudio:async(_id,action,media)=>{if(action==='state')return new Promise(resolve=>release=resolve);return {mediaId:media,playing:true}}})
  await h.attach('a');await h.play('first');const polling=h.poll();await h.play('second');release({mediaId:'first'});await polling
  assert.equal(h.state.value.mediaId,'second')
})
test('unmount closes its session and hidden document pauses source playback',async()=>{
  const calls=[];const h=harness({articleAudio:async(id,action)=>{calls.push([id,action]);return {playing:true}}})
  await h.attach('a');await h.play('m');h.hide();h.unmount();await Promise.resolve()
  assert.deepEqual(calls,[['a','play'],['a','pause'],['a','close']])
})
test('hidden view discards late play response and does not renew playback lease',async()=>{
  let release;const h=harness({articleAudio:async(_id,action)=>action==='play'?new Promise(resolve=>release=resolve):null})
  await h.attach('a');const pending=h.play('m');h.hide();release({playing:true,mediaId:'m'});await pending
  assert.equal(h.state.value,null);assert.equal(h.poll(),undefined);assert.equal(h.busy.value,false)
})
test('cached playback state localizes the bridge error without an extra remote call',async()=>{
  let requests=0
  const h=harness({articleAudio:async()=>{requests++;return {error:'audio',mediaId:'m'}}})
  const previous=uiLocale.value
  try {
    await h.attach('a');await h.play('m')
    applyUiLocale('en-US')
    assert.equal(h.state.value.error,'Could not load audio from iDictation')
    applyUiLocale('zh-CN')
    assert.equal(h.state.value.error,'原站音频加载失败')
    assert.equal(h.state.value.mediaId,'m')
    assert.equal(requests,1)
  } finally {applyUiLocale(previous)}
})
