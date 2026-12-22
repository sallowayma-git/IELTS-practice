import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { test } from 'node:test'
import vm from 'node:vm'
import {createHmac, randomUUID} from 'node:crypto'

const helpers = await readFile(new URL('../../../plug/idictation/product-helpers.js', import.meta.url), 'utf8')
const source = (await Promise.all(['product-source','product-bridge'].map(name =>
  readFile(new URL(`../../../plug/idictation/${name}.js`, import.meta.url), 'utf8')))).join('\n')
const stream = await readFile(new URL('../../../plug/idictation/product-stream.js', import.meta.url), 'utf8')
const guard=await readFile(new URL('../../../src-tauri/src/app/prototype-guard.js',import.meta.url),'utf8')
const discoveredKey='atlas-test-key'
const signerSource=name=>`var ${name}="${discoveredKey}";async function XD(e){let n="";return n=n.replace(/&$/,""),KD(n,${name}).toString(JD)}`
const literalSignerSource=`async function XD(e){let n="";return n=n.replace(/&$/,""),KD(n,"${discoveredKey}").toString(JD)}`
const writes=['readingSubmit','articleMark','articleCollect','articleDictationSave','readerBookmark','readerProgress',
  'readerCompletion','readerAnnotationSave','readerAnnotationDelete']

function helperContext(){
  const context=vm.createContext({crypto:globalThis.crypto,TextEncoder})
  vm.runInContext(helpers,context)
  return context
}

test('prototype guard preserves local protection and product library compatibility',()=>{
  for(const [label,origin,frozen] of [
    ['main','http://tauri.localhost',true],
    ['main','http://127.0.0.1:5173',true],
    ['main','https://www.idictation.cn',true],
    ['idictation-product','https://www.idictation.cn',false],
    ['idictation-product','https://other.invalid',true]
  ]){
    const context=vm.createContext({window:{__TAURI_INTERNALS__:{metadata:{currentWebview:{label}}}},location:{origin}})
    vm.runInContext(guard,context)
    assert.equal(vm.runInContext('Object.isFrozen(Object.prototype)',context),frozen)
    // The source tinycolor class installs a toString on its child prototype.
    const assignment='"use strict"; function Color(){}; Color.prototype.toString=function(){return "color"};'
    if(frozen)assert.throws(()=>vm.runInContext(assignment,context),/read only/)
    else assert.doesNotThrow(()=>vm.runInContext(assignment,context))
  }
})

// Product API mock: records each signed POST as {url,data} with the signing
// fields removed, checks the HMAC, and answers with the product envelope.
async function run({operation='account',value={},input={},origin='https://www.idictation.cn',pathname='/main/book',postError=null,loaded=true,readyState='complete',entrySource=signerSource('YD'),cancelBeforeFetch=false,owner='7',audioCancel=false,audioPending=false}={}) {
  const calls=[]
  const window={};window.top=window
  const media=[]
  class AudioMock {constructor(){media.push(this)}pause(){this.paused=true}play(){if(audioCancel)queueMicrotask(()=>window.__atlasVocabularyAudioRequest.cancel());return audioPending?new Promise(()=>{}):Promise.resolve()}}
  const entry='https://www.idictation.cn/assets/index-test.js'
  const reply=(status,payload)=>({ok:status<400,status,json:async()=>payload,text:async()=>JSON.stringify(payload)})
  const fetch=async (url, options={})=>{
    if (url===entry) {
      calls.push('entry')
      if(cancelBeforeFetch){window.resultSlot.cancel();delete window.resultSlot}
      return {ok:true,text:async()=>entrySource}
    }
    if (!url.startsWith('https://www.idictation.cn/api/')) throw Error('unexpected fetch '+url)
    const {sign,api_key,timestamp,nonce,...data}=JSON.parse(options.body)
    const text=Object.keys({...data,api_key,timestamp,nonce}).sort().map(k=>{const v={...data,api_key,timestamp,nonce}[k];return k+'='+(v!==null&&typeof v==='object'?JSON.stringify(v):v)}).join('&')
    const signedWith=[['discovered',discoveredKey],['fallback','idictation_2024']]
      .find(([,key])=>createHmac('sha256',key).update(text).digest('hex')===sign)?.[0]
    const path=decodeURIComponent(api_key)
    assert.equal(new URL(path,'https://www.idictation.cn/').href,url)
    calls.push({url:path,data,signedWith,credentials:options.credentials,xsrf:options.headers['X-XSRF-TOKEN']})
    const ownerCheck=(operation.startsWith('training')||writes.includes(operation))&&path.endsWith('/login/msg')
    if(postError && !ownerCheck) return postError.http ? reply(postError.http,{message:'error'}) : reply(200,{status:postError.status,message:'error'})
    return reply(200,{status:0,values:ownerCheck?{id:owner}:value})
  }
  const context=vm.createContext({window,AbortController,Audio:AudioMock,URL,atob,btoa,TextEncoder,crypto:globalThis.crypto,fetch,
    location:{origin,pathname},document:{readyState,cookie:'a=1; XSRF-TOKEN=xsrf%2Dtoken',
    querySelectorAll:()=>loaded?[{src:entry}]:[],
    // Bridge route tests use plain-text prompts. HTML presentation is exercised in browser QA.
    createElement:()=>({set innerHTML(value){this.content={textContent:value,querySelectorAll:()=>[]}}})
  }})
  const started=vm.runInContext(`${helpers};${source};startIdictationRead('resultSlot',${JSON.stringify(operation)},${JSON.stringify(input)});`,context)
  for(let i=0;started===true && !window.resultSlot?.ready && !window.resultSlot?.dispatch && i<200;i++)await new Promise(resolve=>setImmediate(resolve))
  return {started,calls:JSON.parse(JSON.stringify(calls)),media,window,result:window.resultSlot?.result && JSON.parse(JSON.stringify(window.resultSlot.result))}
}

test('wordbook reads project only study fields through the signed request', async () => {
  const fixtures = [
    ['account', {}, {id: 7, member: {status: '未开通'}, private: 'hidden'}, {id: 7, memberStatus: '未开通', enterpriseAllowed: false}],
    ['books', {s_id: 158}, [{id: 12, name: 'Book', private: 'hidden'}], [{id: 12, name: 'Book'}]],
    ['chapters', {g_id: 12}, {chapters: [{list: [{id: 23, g_id: 12, name: 'Chapter', private: 'hidden'}]}]}, {chapters: [{list: [{id: 23, g_id: 12, name: 'Chapter'}]}]}],
    ['words', {c_id: 23}, {total: 1, data: [{id: 34, g_id: 12, c_id: 23, word: 'major', private: 'hidden'}]}, {total: 1, data: [{id: 34, g_id: 12, c_id: 23, word: 'major'}]}]
  ]
  for (const [operation,input,value,projected] of fixtures) {
    const result = await run({operation, input, value})
    assert.deepEqual(result.result, {ok: true, value: projected})
    assert.equal(result.calls.length, 2)
    assert.deepEqual(result.calls[1].data, input)
  }
})

test('account projection never exposes credentials or account configuration',async()=>{
  // Generated fixture only: no real account credential is used by this test.
  const {result,calls}=await run({value:{id:7,password:randomUUID(),session_id:'do-not-return',phone_number:'do-not-return',config:{private:'do-not-return'},member:{status:'未开通'},review_auth:false}})
  assert.deepEqual(result,{ok:true,value:{id:7,memberStatus:'未开通',enterpriseAllowed:false}})
  assert.equal(calls[1].url,'/api/study/customer/v1/login/msg')
})
test('speaking reads the two native directories and preserves access flags without account history', async () => {
  for (const part of [1, 2]) {
    const row = {id:901,oral_materials_id:17,part_type:part,mkt_oral_materials_title:'Activities',
      mkt_oral_materials_lock:0,is_offline:0,practice_results:[{id:'private'}]}
    const {result,calls} = await run({operation:'speakingPart'+part,value:{
      list:[row],non_mainland_list:[],practiced_list:[row]
    }})
    assert.equal(calls[1].url,'/api/study/kouyu-zhenti/v1/part'+part+'/list')
    assert.equal(JSON.stringify(calls[1].data),'{}')
    assert.deepEqual(result.value[0],[{id:17,title:'Activities',part,locked:0,offline:0}])
    assert.doesNotMatch(JSON.stringify(result),/private/)
  }
})
test('speaking topic keeps cue card and follow-ups with the original material ID', async () => {
  const question = (id, title) => ({topic_issues_id:id,oral_materials_id:17,mkt_topic_issues_title:title,
    problem_prompt:'When?',practice_results:[{id:'private'}],
    answer_ideas:{question_audio_url:'https://audio-1-cdn.idictation.cn/question.mp3',
      ideas:[{title_en:'Activities',points:[{en:'Go cycling'}],band_6_0:{en:'A sample.'}}]}})
  const value = {topic:{id:901,oral_materials_id:17,part_type:2,mkt_oral_materials_title:'Activities',
    mkt_oral_materials_lock:0,is_offline:0,detail_text:JSON.stringify({
      tIssuesPart2:[question(7,'Describe an activity.')],mktTopicIssuesList:[question(8,'Why?')]
    })}}
  const {result,calls} = await run({operation:'speakingTopic',input:{topicId:'17'},value})
  assert.equal(calls[1].url,'/api/study/kouyu-zhenti/v1/show/17')
  assert.equal(JSON.stringify(calls[1].data),'{}')
  assert.deepEqual(result.value.questions.map(row=>row.part),[2,3])
  assert.equal(result.value.questions[0].ideas[0].samples[0].en,'A sample.')
  assert.doesNotMatch(JSON.stringify(result),/private/)
  const invalid = await run({operation:'speakingTopic',input:{topicId:'17/submit'},value})
  assert.equal(invalid.calls.length,0)
  assert.equal(invalid.result.ok,false)
})
test('login expiry and access limits are distinguished from network failures',async()=>{
  for(const [options,error] of [
    [{postError:{status:401}},'expired'],
    [{pathname:'/login',postError:{status:1}},'expired'],
    [{postError:{http:401}},'expired'],
    [{postError:{http:403}},'restricted'],
    [{postError:{http:468}},'restricted'],
    [{postError:{http:503}},'service'],
    [{pathname:'/login',postError:{http:429}},'restricted'],
    [{pathname:'/login',postError:{http:503}},'service'],
    [{pathname:'/login',postError:{http:200}},'format'],
    [{postError:{status:1}},'request'],
    [{value:{}},'expired']
  ]){
    const {result}=await run(options)
    assert.deepEqual(result,{ok:false,error})
  }
})
test('wrong origin, loading page, and unsupported operation never request data',async()=>{
  for(const [options,status] of [[{origin:'https://other.invalid'},false],[{readyState:'loading'},'loading'],[{operation:'pay'},false]]){
    const result=await run(options);assert.equal(result.started,status);assert.deepEqual(result.calls,[])
  }
})

test('every request is signed with the key discovered in the loaded product entry',async()=>{
  for(const entrySource of [signerSource('KEY'), signerSource('$k'), literalSignerSource]){
    const {result,calls}=await run({value:{id:7},entrySource})
    assert.equal(result.value.id,7)
    assert.equal(calls[0],'entry')
    assert.equal(calls[1].url,'/api/study/customer/v1/login/msg')
    assert.equal(calls[1].signedWith,'discovered')
    assert.equal(calls[1].xsrf,'xsrf-token')
    assert.equal(calls[1].credentials,'same-origin')
  }
  const fallback=await run({value:{id:7},entrySource:'export{}'})
  assert.equal(fallback.calls[1].signedWith,'fallback')
  const unloaded=await run({value:{id:7},loaded:false})
  assert.deepEqual(unloaded.calls.map(call=>call.signedWith ?? call),['fallback'])
})

test('local signing matches the product wire format',async()=>{
  const context=helperContext()
  const body={b:2,a:'x y',list:[1,{c:2}],nested:{z:1},api_key:encodeURIComponent('/api/x'),timestamp:1700000000,nonce:'abc'}
  const text='a=x y&api_key=%2Fapi%2Fx&b=2&list=[1,{"c":2}]&nested={"z":1}&nonce=abc&timestamp=1700000000'
  assert.equal(await context.idictationSign(body,'idictation_2024'),createHmac('sha256','idictation_2024').update(text).digest('hex'))
  assert.equal(context.idictationSigningKey(signerSource('YD')),discoveredKey)
  assert.equal(context.idictationSigningKey(literalSignerSource),discoveredKey)
  assert.equal(context.idictationSigningKey('const YD="x";function f(){}'),null)
})

test('supplemental writing uses the selected bank and avoids refetching inline prompts', async () => {
  const list = await run({operation:'writingJijingTask2',input:{type:0,content_category:''},
    value:{list:[{paper_id:8,test_id:18,name:'Essay',content_is_preview:true,content:'Preview'}]}})
  assert.equal(list.calls.at(-1).url,'/api/study/xiezuo-jijing/v1/dazuowen/list')
  assert.deepEqual(list.result.value,[{paperId:8,testId:18,title:'Essay',inline:null}])
  const input={bank:'general',task:'task2',paperId:8,testId:18,inline:null}
  const paper = {test_id:'18',dazuowen:{paper_id:'8',content:'An essay prompt.'}}
  for (const value of [paper,{values:paper}]) {
    const detail = await run({operation:'writingExtraPrompt',input,value})
    assert.equal(detail.calls.at(-1).url,'/api/study/xiezuo-g-zhenti/v1/test/show/18')
    assert.deepEqual(detail.result.value,{prompt:'An essay prompt.',image:null})
  }
  for (const value of [{...paper,test_id:19},{...paper,dazuowen:{...paper.dazuowen,paper_id:9}}]) {
    const invalid = await run({operation:'writingExtraPrompt',input,value:{values:value}})
    assert.deepEqual(invalid.result,{ok:false,error:'request'})
  }
  const inline = await run({operation:'writingExtraPrompt',input:{...input,inline:{content:'Inline prompt.',image:''}}})
  assert.deepEqual(inline.calls,[])
  assert.equal(inline.result.value.prompt,'Inline prompt.')
  const tree = await run({operation:'writingGeneralTask2',input:{content_category:''},value:{books:[{
    children:[{test_id:'18',children:[{id:'8',title:'Essay',detail_raw_payload:JSON.stringify({content:'Full prompt.'})}]}]
  }]}})
  assert.equal(tree.calls.at(-1).url,'/api/study/xiezuo-g-zhenti/v1/dazuowen/list')
  assert.deepEqual(tree.result.value,[{paperId:8,testId:18,title:'Essay',inline:{content:'Full prompt.',image:''}}])
  const chart = await run({operation:'writingExtraPrompt',input:{...input,bank:'jijing',task:'task1',
    inline:{content:'Describe this chart.',image:'data:image/png;base64,iVBORw0KGgo='}}})
  assert.equal(chart.result.value.image,'data:image/png;base64,iVBORw0KGgo=')
})

test('Jijing listening keeps the native catalog, detail route and part media', async () => {
  const catalog = await run({operation:'listeningJijingCatalog',value:{tests:[
    {name:'Mixed entry',listening:{test_id:18,name:'Listening title',parts:[{paper_id:8,practice_result:'private'}]}},
    {name:'Reading only',listening:null}
  ]}})
  assert.equal(catalog.calls.at(-1).url,'/api/study/zhenti/v1/combined/jijing/list')
  assert.deepEqual(catalog.result.value,[{id:18,title:'Listening title',parts:[{paper_id:8}]}])
  const detail = await run({operation:'listeningJijingExam',input:{testId:'18'},value:{parts:[{
    paper_id:8,file_url:'https://audio-1-cdn.idictation.cn/part.mp3',content:[],
    question_number:[0],question:[{type:5,group_id:41,list:[{id:22,number:1}]}]
  }]}})
  assert.equal(detail.calls.at(-1).url,'/api/study/zhenti/v1/jj/test/show/18')
  assert.deepEqual(detail.result.value.parts[0].question_number,[1])
  assert.equal(detail.result.value.parts[0].file_url,'https://audio-1-cdn.idictation.cn/part.mp3')
  const part = await run({operation:'listeningJijingPart',input:{testId:'8'},value:{
    paper_id:8,title:'Part 3',content:[],question:[{type:5,group_id:41,list:[{id:22,number:21}]}]
  }})
  assert.equal(part.calls.at(-1).url,'/api/study/zhenti/v1/jj/part/show/8')
  assert.deepEqual(part.result.value.question_number,[21])
})

test('Academic reading uses only its original catalog, detail and submission routes', async () => {
  const catalog = await run({ operation:'readingCatalog', value:{ books:[{name:'剑雅21',children:[
    {name:'Test 1',reading:{test_id:2101,practice_result:{answer:'private'}}}
  ]}] } })
  assert.deepEqual(catalog.result.value, [{id:2101,title:'剑雅21 Test 1'}])
  assert.equal(catalog.calls[1].url, '/api/study/zhenti/v1/combined/jianya/list')
  assert.deepEqual(catalog.calls[1].data,{with_practice_summary:1})
  const detail = await run({operation:'readingExam',input:{testId:'2101'},value:{test_id:2101,parts:[],
    practice_result_shoudong:{id:4,action:'手动提交',answer:[],ai_review:'omit'}}})
  assert.equal(detail.calls[1].url,'/api/study/yuedu-zhenti/v1/jianya/test/show/2101')
  assert.equal(detail.result.value.practice_result_shoudong.ai_review,undefined)
  const invalid = await run({operation:'readingExam',input:{testId:'2101?other=1'}})
  assert.equal(invalid.calls.length,0)
  const body = {key:9,answer:[],jianya_test_id:'2101',action:'手动提交'}
  const response = await run({operation:'readingSubmit',input:{expectedOwner:'7',request:body},value:[]})
  assert.equal(response.calls.at(-1).url,'/api/study/yuedu-zhenti/v1/submit')
  assert.deepEqual(JSON.parse(JSON.stringify(response.calls.at(-1).data)),body)
  const wrongOwner = await run({operation:'readingSubmit',owner:'8',input:{expectedOwner:'7',request:body}})
  assert.equal(wrongOwner.result.error,'account')
  assert.equal(wrongOwner.calls.length,2)
})
test('manual reading cannot reach the submit endpoint before durable dispatch permission', async () => {
  const input = { expectedOwner: '7', awaitDispatch: true, request: { key: 9, action: '手动提交' } }
  const paused = await run({ operation: 'readingSubmit', input })
  assert.equal(typeof paused.window.resultSlot.dispatch, 'function')
  assert.equal(paused.calls.some(row => row.url?.endsWith('/submit')), false)
  paused.window.resultSlot.cancel()
  const wrong = await run({ operation: 'readingSubmit', input, owner: '8' })
  assert.equal(wrong.result.error, 'account')
  assert.equal(wrong.window.resultSlot.dispatch, undefined)
  for (const value of [{}, { submissionState: 'rejected_before_write' }]) {
    const ready = await run({ operation: 'readingSubmit', input, value })
    const slot = ready.window.resultSlot
    slot.dispatch()
    assert.equal(slot.dispatch, undefined)
    for (let i = 0; !slot.ready && i < 200; i++) await new Promise(resolve => setImmediate(resolve))
    assert.equal(slot.ready, true)
    assert.equal(slot.result.error, value.submissionState ? 'readingRejected' : undefined)
  }
})

test('Academic listening sends the native read routes and projects track without remote result data', async () => {
  const catalog = await run({operation:'listeningCatalog',value:{books:[{name:'剑雅21',children:[
    {name:'Test 1',reading:{test_id:41},listening:{test_id:2101,practice_result:'private'}}
  ]}]}})
  assert.equal(catalog.calls.at(-1).url,'/api/study/zhenti/v1/combined/jianya/list')
  assert.deepEqual(catalog.result.value,[{id:2101,title:'剑雅21 Test 1'}])
  const exam = await run({operation:'listeningExam',input:{testId:'2101'},value:{
    test_id:2101,practice_result:{answer:'private'},parts:[{
      paper_id:22,full_audio:'entire.mp3',file_url:'part.mp3',content:[
        {en_text:'Test sentence',start_time:123,end_time:124,ai_analysis:'private'}
      ],question:[{type:5,list:[{id:2,display_answer:'one',ai_analyze:'private'}]}]
    }]
  }})
  assert.equal(exam.calls.at(-1).url,'/api/study/zhenti/v1/test/show/2101')
  assert.deepEqual(JSON.parse(JSON.stringify(exam.calls.at(-1).data)),{})
  assert.equal(exam.result.value.parts[0].full_audio,'entire.mp3')
  assert.doesNotMatch(JSON.stringify(exam.result.value),/private|part\.mp3/)
  const malformed = await run({operation:'listeningExam',input:{testId:'2101?other=1'}})
  assert.deepEqual(malformed.calls,[])
})

test('Academic writing selects one granted task and never imports an unknown chart URL', async () => {
  const list = await run({operation:'writingCatalog',value:{books:[{book_id:21,name:'剑雅21',children:[
    {name:'Test 1',writing:{test_id:2101,xiaozuowen:{paper_id:11},dazuowen:{paper_id:12}}}
  ]}]}})
  assert.equal(list.calls.at(-1).url,'/api/study/zhenti/v1/combined/jianya/list')
  assert.deepEqual(list.result.value,[{id:2101,bookId:21,title:'剑雅21 Test 1',task1:11,task2:12}])
  const value={test_id:2101,book_id:21,xiaozuowen:{paper_id:11,content:'Chart question',img_url:'https://example.test/chart.png'},
    dazuowen:{paper_id:12,content:'Essay question',img_url:'',answer:'Private',score_url:'Private'}}
  const args={operation:'writingExam',input:{testId:'2101',task:'task2',bookId:21,paperId:12},value}
  const essay=await run(args)
  assert.equal(essay.calls.at(-1).url,'/api/study/xiezuo-zhenti/v1/test/show/2101')
  assert.deepEqual(JSON.parse(JSON.stringify(essay.calls.at(-1).data)),{})
  assert.deepEqual(essay.result,{ok:true,value:{testId:2101,bookId:21,paperId:12,prompt:'Essay question',image:null}})
  const chart=await run({...args,input:{...args.input,task:'task1',paperId:11}})
  assert.deepEqual(chart.result,{ok:false,error:'writingImage'})
  assert.equal(chart.calls.length,2)
  const chartUrl='https://xxf-audio.oss-cn-beijing.aliyuncs.com/paper/chart.png'
  const external=await run({...args,input:{...args.input,task:'task1',paperId:11},value:{
    ...value,xiaozuowen:{...value.xiaozuowen,img_url:chartUrl}
  }})
  assert.equal(external.result.value.chartUrl,chartUrl)
  assert.equal(external.result.value.image,undefined)
  const embedded = await run({...args,input:{...args.input,task:'task1',paperId:11},value:{
    ...value,xiaozuowen:{...value.xiaozuowen,img_url:'data:image/png;base64,iVBORw0KGgo='}
  }})
  assert.equal(embedded.result.value.image,'data:image/png;base64,iVBORw0KGgo=')
  const wrong=await run({...args,input:{...args.input,paperId:13}})
  assert.deepEqual(wrong.result,{ok:false,error:'request'})
})

test('synonym reads use original product operations and return only study fields', async () => {
  const cases = [
    ['synonymBooks', 'book/list', {}, [
      {id:1,name:'同义替换',pair_count:5,version:9,user_id:'private'}
    ], [{id:1,name:'同义替换',pair_count:5}]],
    ['synonymChapters', 'chapter/list', {book_id:1}, {
      book:{id:1,user_id:'private'},categories:[{id:3,name:'类别',chapters:[
        {id:36,category_id:3,name:'章节',pair_count:5,group_progress:['private']}
      ]}]
    }, {book:{id:1},categories:[{id:3,name:'类别',chapters:[{id:36,category_id:3,name:'章节',pair_count:5}]}]}],
    ['synonymChapter', 'chapter/detail', {chapter_id:36}, {
      book:{id:1},category:{id:3},chapter:{id:36},groups:[{
        id:4,chapter_id:36,version:5,pair_count:1,progress:{latest_run:'private'},pairs:[
          {id:9,group_id:4,is_delete:0,left_text:'major',right_text:'significant',meaning_zh:'重要的',
            sources:[{editor_url:'private'}],right_audio:{uk:'private'}}
        ]
      }]
    }, {book:{id:1},category:{id:3},chapter:{id:36},groups:[{
      id:4,chapter_id:36,version:5,pair_count:1,pairs:[
        {id:9,group_id:4,is_delete:0,left_text:'major',right_text:'significant',meaning_zh:'重要的'}
      ]
    }]}]
  ]
  for (const [operation, path, input, value, expected] of cases) {
    const {calls, result} = await run({operation,input,value})
    assert.deepEqual(calls[0], 'entry')
    assert.equal(calls.length, 2)
    assert.equal(calls[1].url, '/api/study/synonym/v1/' + path)
    assert.deepEqual(calls[1].data, input)
    assert.deepEqual(result, {ok:true,value:expected})
  }
  const invalid=await run({operation:'synonymChapter',input:{chapter_id:9007199254740992}})
  assert.deepEqual(invalid.result,{ok:false,error:'request'})
  assert.deepEqual(invalid.calls,[])
})
test('cancelled slot cannot make a late business request',async()=>{
  const {calls,result}=await run({cancelBeforeFetch:true})
  assert.deepEqual(calls,['entry']);assert.equal(result,undefined)
})
test('word projection excludes source account and remote practice session',async()=>{
  const {result}=await run({operation:'words',value:{total:1,last_key:'private-round',existing_id:[1],data:[{id:1,g_id:2,c_id:3,word:'major',translate:'主要的',user_id:7,lexicon_id:0,'phonetic-m':'https://media.invalid/private'}]}})
  assert.deepEqual(result,{ok:true,value:{total:1,data:[{id:1,g_id:2,c_id:3,word:'major',translate:'主要的'}]}})
})

test('wrong-word import projects only local review fields under the observed source request',async()=>{
  const input={error_dates:[],recently:false,c_ids:[],g_ids:[],error_nums:[],page:1,pagesize:200}
  const {result,calls}=await run({operation:'mistakeWords',input,value:{
    current_page:1,last_page:1,per_page:200,total:1,
    data:[{id:52,user_id:'7',is_delete:0,error_word:'wrong-typed',lexicon:{
      id:11,word:'resilient',translate:'有韧性的',phonetic_transcription:'x','phonetic-m':'private-url'
    }}],error_practice_draft:{key:'private'}
  }})
  assert.equal(calls.at(-1).url,'/api/study/lexicon/v1/error/list')
  assert.deepEqual(JSON.parse(JSON.stringify(calls.at(-1).data)),input)
  assert.deepEqual(result,{ok:true,value:{current_page:1,last_page:1,per_page:200,total:1,data:[
    {id:52,user_id:'7',is_delete:0,lexicon:{id:11,word:'resilient',translate:'有韧性的',phonetic_transcription:'x'}}
  ]}})
})

test('article collections preserve only playback data and use the original list request',async()=>{
  const input={collect_date:[],error_tags:[],jingting_choices:[],page:1,pagesize:50}
  const {calls,result}=await run({operation:'articleCollections',input,value:{
    current_page:1,per_page:50,last_page:1,total:1,next_page_url:'private',
    data:[{id:72,user_id:'7',notes:'private',article_content:{
      id:11,content:'Sentence',translate:'句子',phonetic:'audio',start_time:'1000',end_time:'2000',
      grammar_analysis:'private'
    }}]
  }})
  assert.equal(calls.at(-1).url,'/api/study/article/v2/collect/list')
  assert.deepEqual(JSON.parse(JSON.stringify(calls.at(-1).data)),input)
  assert.doesNotMatch(JSON.stringify(result),/private/)
  assert.equal(result.value.data[0].article_content.end_time,'2000')
})

test('Reader transfer excludes private annotations, progress and user identity',async()=>{
  const {result,calls}=await run({operation:'readerDocument',value:{
    document:{id:2,user_id:999},version:{id:245,document_id:2},
    blocks:[{id:1,text:'Hello',payload:{private:'omit'},sentences:[{id:9,translation:'你好',user_id:999,bookmarked:true}]}],
    media:[],annotations:[{note:'private'}],progress:{lock_version:9},user_id:999
  }})
  assert.equal(calls[1].url,'/api/study/reader/v1/documents/show')
  assert.deepEqual(result,{ok:true,value:{document:{id:2},version:{id:245,document_id:2},blocks:[{id:1,text:'Hello',sentences:[{id:9,translation:'你好'}]}],media:[],bookmarked:[],sentenceAnnotations:[],progress:{lock_version:9},completedAt:null}})
})

test('Reader writes one anchored annotation using the native version and lock fields', async () => {
  const anchor={block_key:'p1',start:0,end:6,quote:'Hello.'}
  const request={document_id:2,version_id:245,client_key:'draft',kind:'note',quote:'Hello.',
    anchor_segments:[anchor],note:'A note',lock_version:0,sentence_ids:[9]}
  const saved=await run({operation:'readerAnnotationSave',input:{request,expectedOwner:'7'},value:{
    id:4,client_key:'draft',kind:'note',note:'A note',lock_version:1,anchor_segments:[anchor],user_id:'hidden'
  }})
  assert.equal(saved.calls.at(-1).url,'/api/study/reader/v1/annotations/save')
  assert.deepEqual(JSON.parse(JSON.stringify(saved.calls.at(-1).data)),request)
  assert.equal(saved.result.value.user_id,undefined)
  const removed=await run({operation:'readerAnnotationDelete',input:{request:{id:4,lock_version:1},expectedOwner:'7'}})
  assert.equal(removed.calls.at(-1).url,'/api/study/reader/v1/annotations/delete')
  assert.deepEqual(removed.result,{ok:true,value:true})
})

test('Reader saves a versioned position and marks completion through native contracts', async () => {
  const position={document_id:2,block_key:'p1',text_offset:31,lock_version:4}
  const saved=await run({operation:'readerProgress',input:{...position,expectedOwner:'7'},
    value:{lock_version:5,user_id:'private'}})
  assert.equal(saved.calls.at(-1).url,'/api/study/reader/v1/progress/save')
  assert.deepEqual(JSON.parse(JSON.stringify(saved.calls.at(-1).data)),position)
  assert.deepEqual(saved.result,{ok:true,value:{lock_version:5}})
  const complete=await run({operation:'readerCompletion',input:{document_id:2,expectedOwner:'7'},
    value:{document_id:2,completed:true,completed_at:'2026-11-27T12:00:00Z'}})
  assert.equal(complete.calls.at(-1).url,'/api/study/reader/v1/progress/completion/set')
  assert.deepEqual(JSON.parse(JSON.stringify(complete.calls.at(-1).data)),{document_id:2,completed:true})
  assert.equal(complete.result.value.completed,true)
})

test('Reader bookmarks match exact sentence anchors and use the native set receipt',async()=>{
  const {result}=await run({operation:'readerDocument',value:{
    document:{id:2},version:{id:245,document_id:2},
    blocks:[{id:1,block_key:'p1',text:'😀 Hello. Goodbye.',sentences:[
      {id:9,start_offset:3,end_offset:9},{id:10,start_offset:10,end_offset:18}]}],
    media:[],annotations:[
      {kind:'bookmark',anchor_segments:[{block_key:'p1',start:3,end:9,quote:'Hello.'}],note:'private'},
      {kind:'bookmark',anchor_segments:[{block_key:'p1',start:10,end:18,quote:'Changed.'}]}
    ]
  }})
  assert.deepEqual(result.value.bookmarked,[9])
  assert.doesNotMatch(JSON.stringify(result),/private/)
  const input={document_id:2,version_id:245,sentence_id:9,collected:true,expectedOwner:'7'}
  const added=await run({operation:'readerBookmark',input,value:{collected:true,annotation:{id:8,kind:'bookmark',note:'private'}}})
  assert.equal(added.calls.at(-1).url,'/api/study/reader/v1/sentences/bookmarks/set')
  assert.deepEqual(JSON.parse(JSON.stringify(added.calls.at(-1).data)),{document_id:2,version_id:245,sentence_id:9,collected:true})
  assert.deepEqual(added.result,{ok:true,value:true})
  const unknown=await run({operation:'readerBookmark',input,value:{collected:true,annotation:{id:8,kind:'note'}}})
  assert.equal(unknown.result.ok,false)
  const removed=await run({operation:'readerBookmark',input:{...input,collected:false},value:{collected:false}})
  assert.deepEqual(removed.result,{ok:true,value:false})
})
test('Reader collection reads the original page without exporting private annotation content',async()=>{
  const input={subject:'reading',kind:'all',page:1,page_size:20}
  const {calls,result}=await run({operation:'readerCollections',input,value:{
    page:1,total:1,page_size:20,items:[{available:true,user_id:'private',annotations:[{text:'private'}],
      document:{id:2,title:'Article',subject:'reading',private:true},
      sentence:{id:7,document_version_id:245,text:'A sentence.',translation:'一句话',private:true}
    }]
  }})
  assert.equal(calls.at(-1).url,'/api/study/reader/v1/sentences/collections/list')
  assert.deepEqual(JSON.parse(JSON.stringify(calls.at(-1).data)),input)
  assert.doesNotMatch(JSON.stringify(result),/private/)
  assert.equal(result.value.items[0].sentence.document_version_id,245)
})
test('article material transfer keeps canonical identity and only the marking fields',async()=>{
  const {result}=await run({operation:'articleDocument',value:{total:1,sentence_mode:'short',canonical_g_id:1,canonical_c_id:2,last_key:'42',
    data:[{id:3,g_id:4,c_id:5,content:'Hello',translate:'你好',error_article:'private answer',is_collection:1,article_content_collect:{note:'private'},phonetic:'https://audio-1-cdn.idictation.cn/a.mp3'}]}})
  assert.deepEqual(result,{ok:true,value:{total:1,sentence_mode:'short',canonical_g_id:1,canonical_c_id:2,last_key:'42',
    data:[{id:3,g_id:4,c_id:5,content:'Hello',translate:'你好',phonetic:'https://audio-1-cdn.idictation.cn/a.mp3',markCompleted:null,collected:true}]}})
})
test('article dictation restores only submitted answers and saves with the native score', async () => {
  const restored = await run({operation:'articleDocument',value:{existing_id:[11,12],data:[
    {id:11,error_article:'Previous answer'},
    {id:12,error_article:'Unsubmitted answer',practice_state:{status:'pending'}},
    {id:13,error_article:'No record'}
  ]}})
  assert.deepEqual(restored.result.value.data.map(row=>row.dictation),[{answer:'Previous answer',accuracy:null},undefined,undefined])
  const input = {articleId:11,expectedOwner:'7',key:'42',reference:'The answer.',answer:'The answers.'}
  const save = await run({operation:'articleDictationSave',input})
  assert.equal(save.calls.at(-1).url,'/api/study/article/v1/practice/result')
  assert.deepEqual(JSON.parse(JSON.stringify(save.calls.at(-1).data)),{
    key:'42',article_id:11,type:'fail',error_word:'The answers.'
  })
  assert.deepEqual(save.result,{ok:true,value:'0.50'})
})

test('article mark and automatic collection use separate native calls and verify owner', async()=>{
  const input={articleId:17,choice:2,key:'123',expectedOwner:'7'}
  const mark=await run({operation:'articleMark',input,value:{private:'ignored'}})
  assert.equal(mark.calls.at(-1).url,'api/study/article/v1/practice/biaoji/result')
  assert.deepEqual(JSON.parse(JSON.stringify(mark.calls.at(-1).data)),{article_id:17,choice:2,key:'123'})
  assert.deepEqual(mark.result,{ok:true,value:true})
  const collect=await run({operation:'articleCollect',input})
  assert.equal(collect.calls.at(-1).url,'/api/study/article/v1/collect/add/17')
  assert.deepEqual(collect.calls.at(-1).data,{})
  const changed=await run({operation:'articleCollect',input,owner:'8'})
  assert.deepEqual(changed.result,{ok:false,error:'account'})
  assert.equal(changed.calls.length,2)
})

const answerInput={word:{word:'ice cream',various_words:['gelato'],spelling_combinations:[]},typed:'ICE  CREAM',dictionary:{},ignoreCase:true,expectedOwner:'7',cycle:true,hasFuture:false,request:{key:'123',lexicon_id:55,mode:3,sence:1}}
test('training calls original normalizers and submits exact source body once',async()=>{
  const {calls,result}=await run({operation:'trainingAnswer',input:answerInput,value:''})
  assert.deepEqual(result,{ok:true,value:{correct:true}})
  const request=calls.at(-1)
  assert.equal(request.url,'/api/study/lexicon/v1/practice/result')
  assert.deepEqual(JSON.parse(JSON.stringify(request.data)),{key:'123',lexicon_id:55,mode:3,sence:1,type:'success',if_learned:1})
  const failed=await run({operation:'trainingAnswer',input:{...answerInput,typed:'wrong',choiceCorrect:false,hasFuture:true},value:''})
  assert.deepEqual(JSON.parse(JSON.stringify(failed.calls.at(-1).data)),{key:'123',lexicon_id:55,mode:3,sence:1,type:'fail',error_word:'',if_learned:0})
})
test('changed account blocks training writes before submission',async()=>{
  for(const operation of ['trainingAnswer','trainingFinish']){
    const {calls,result}=await run({operation,input:answerInput,owner:'8'})
    assert.deepEqual(result,{ok:false,error:'account'})
    assert.equal(calls.filter(v=>typeof v==='object').length,1)
    assert.ok(calls.at(-1).url.endsWith('/login/msg'))
  }
})
test('source Audio survives cleanup only after the host accepts its receipt',async()=>{
  const input={url:'https://lbxl-audio.oss-cn-beijing.aliyuncs.com/example.mp3',speed:1.2,sessionId:'training-1'}
  const cancelled=await run({operation:'trainingAudio',input,audioCancel:true,audioPending:true})
  assert.equal(cancelled.result.ok,false)
  assert.equal(cancelled.media[0].paused,true)
  assert.equal(cancelled.media[0].src,'')
  const playing=await run({operation:'trainingAudio',input})
  assert.deepEqual(playing.result,{ok:true,value:{playing:true}})
  playing.window.resultSlot.keepAudio=true
  playing.window.resultSlot.cancel()
  assert.equal(playing.media[0].paused,undefined)
  assert.equal(playing.media[0].atlasSessionId,'training-1')
  const lostReceipt=await run({operation:'trainingAudio',input})
  assert.equal(lostReceipt.window.resultSlot.ready,true)
  lostReceipt.window.resultSlot.cancel()
  assert.equal(lostReceipt.media[0].paused,true)
  assert.equal(lostReceipt.media[0].src,'')
})

test('local normalizers keep the product numeric, accent and variant grading',async()=>{
  for(const [word,typed,variants,combinations,expected] of [
    ['ice cream','ICECREAM',[],[],true],['Straße','strasse',[],[],true],
    ['one','1',[],[],true],['colour','color',['color'],[],true],
    ['colour','color',['color'],['only-one'],true],
    ['colour','color',['color'],['couleur','hue'],false],
    ['major','mayor',[],[],false],['word','',[],[],false]
  ]){
    const input={...answerInput,word:{word,various_words:variants,spelling_combinations:combinations},typed,dictionary:{'1':'one'}}
    const {result}=await run({operation:'trainingAnswer',input,value:''})
    assert.deepEqual(result,{ok:true,value:{correct:expected}},`${word}/${typed}`)
  }
})

test('local sentence score and cloze match the product without a business POST', async () => {
  // Expected scores were produced by the product's own function (index-1ce49ad8.js).
  for (const [reference, answer, expected] of [
    ["We can't stay.","We can not stay!",'1.00'],["We can't stay.",'We can stay.','0.67'],
    ['The answer.','The answers.','0.50'],["It's 3.5 km.",'it has 3.5 km','1.00'],["I'd go",'I would go','1.00']
  ]) {
    const result = await run({operation:'articleSentenceScore', input:{reference, answer}})
    assert.equal(result.result.value, expected)
    assert.deepEqual(result.calls,[])
  }
  const reference = "We can't stay."
  const sentence = {content:reference,cloze_details:{source_content:reference,schema_version:1,tokenizer_version:1,
    tokens:[{index:1,start:3,end:8,kind:'word',text:"can't"}],
    candidates:[{start_token:1,end_token:1,exact:"can't",types:['logic_signal']}]}}
  const result = await run({operation:'articleCloze', input:{sentence,categories:['logic_signal']}})
  assert.deepEqual(result.result.value,[{text:'We '},{text:"can't",blank:true,id:'1'},{text:' stay.'}])
  assert.deepEqual(result.calls,[])
  const stale = await run({operation:'articleCloze', input:{sentence:{...sentence,content:'Changed.'},categories:['logic_signal']}})
  assert.deepEqual(stale.result.value,[])
})

const papers = JSON.parse(await readFile(new URL('../fixtures/idictation/observed-exams.json',import.meta.url),'utf8'))
function productPage() {
  const origin='https://www.idictation.cn'
  const location={origin,pathname:'/main/book',href:origin+'/main/book'}
  const base=origin+'/api/study/'
  let now=0
  class Xhr extends EventTarget {
    open(method,url){this.responseURL=url}
    send(body){this.body=body}
    getResponseHeader(){return this.mime ?? 'application/json; charset=utf-8'}
    reply(values,overrides={}){
      Object.assign(this,{status:200,responseText:JSON.stringify({status:0,values})},overrides)
      this.dispatchEvent(new Event('loadend'))
    }
  }
  const window=new EventTarget()
  window.top=window
  window.fetch=async url=>{
    const response=Response.json({status:0,values:{...papers.listening,test_id:2102,private:'not projected'}})
    Object.defineProperty(response,'url',{value:url})
    return response
  }
  const context=vm.createContext({window,location,XMLHttpRequest:Xhr,URL,AbortController,
    TextEncoder,TextDecoder,Date:{now:()=>now},setTimeout:(fn,ms)=>setTimeout(fn,ms).unref(),
    clearTimeout,document:{readyState:'complete',querySelectorAll(){throw Error('unexpected fallback')},
      createElement:()=>({set innerHTML(v){this.content={textContent:v,querySelectorAll:()=>[]}}})}})
  vm.runInContext(source+'\n'+stream+'\ninstallIdictationStream()',context)
  const request=(path,params={})=>{
    const x=new Xhr()
    x.open('POST',new URL(path,base).href)
    x.send(JSON.stringify(params))
    return x
  }
  const login=id=>request('customer/v1/login/msg').reply({id,member:{status:'ok'},private:'omit'})
  const read=async(op,input={})=>{
    context.startIdictationRead('slot',op,input)
    for(let i=0;i<100 && !window.slot.ready;i++) await new Promise(resolve=>setTimeout(resolve,2))
    assert.equal(window.slot.result?.ok,true,JSON.stringify(window.slot.result))
    return JSON.parse(JSON.stringify(window.slot.result.value))
  }
  login(7)
  return {window,location,request,login,read,base,take:window.__atlasSource.take,advance:ms=>{now+=ms}}
}

test('one native XHR supplies three projected catalogs without an entry script or a second POST',async()=>{
  const page=productPage()
  assert.equal(page.take('account',{}),undefined)
  assert.deepEqual(await page.read('account',{fromPage:true}),{id:7,memberStatus:'ok',enterpriseAllowed:false})
  const xhr=page.request('zhenti/v1/combined/jianya/list',{with_practice_summary:1})
  const first=page.read('readingCatalog')
  xhr.reply({books:[{book_id:21,name:'Book',children:[{name:'Test',reading:{test_id:1,private:42},
    listening:{test_id:2},writing:{test_id:3,xiaozuowen:{paper_id:4}}}]}]})
  assert.deepEqual(await first,[{title:'Book Test',id:1}])
  assert.deepEqual(await page.read('listeningCatalog'),[{title:'Book Test',id:2}])
  assert.deepEqual(await page.read('writingCatalog'),[{title:'Book Test',id:3,bookId:21,task1:4,task2:null}])
  assert.equal(page.take('readingCatalog',{}),undefined)
  assert.match(xhr.responseText,/private/)
})

test('observation binds scope, account, page and lifetime and rejects late replies',async()=>{
  const {request,login,take,location,advance}=productPage()
  const params={s_id:158,scene_type:1,check_data:1}
  const books=()=>request('lexicon/v1/group/list',params)
  const value=[{id:7,type:'lexicon',extra:true}]
  books().reply(value)
  assert.equal(take('books',{...params,s_id:152}),undefined)
  assert.equal(take('books',params)[0].extra,undefined)
  const late=books()
  login(8)
  late.reply(value)
  assert.equal(take('books',params),undefined)
  books().reply(value)
  location.pathname='/other'
  assert.equal(take('books',params)[0].id,7)
  books().reply(value)
  advance(91000)
  assert.equal(take('books',params),undefined)
  for(const changes of [{status:429},{mime:'text/html'},{responseText:'{"status":1,"values":[]}'},
    {responseURL:'https://other.invalid/'},{responseText:' '.repeat(4*1024*1024+1)}]){
    books().reply(value,changes)
    assert.equal(take('books',params),undefined)
  }
  request('lexicon/v2/chapter/list',{g_id:42}).reply({chapters:[{title:'Unit',list:[]}]})
  assert.equal(take('chapters',{g_id:7}),undefined)
  assert.equal(take('chapters',{g_id:42}).chapters[0].title,'Unit')
})

test('observed paper is never a result readback, wrong paper, submission or replay',async()=>{
  const {request,read,take}=productPage()
  const path='yuedu-zhenti/v1/jianya/test/show/2102'
  const input={testId:'2102',fromPage:true}
  const value={...papers.reading,test_id:2102,ai_review:'omit'}
  request(path,{result:{id:1}}).reply(value)
  assert.equal(take('readingExam',input),undefined)
  request(path).reply({...value,practice_result:{user_id:7,action:'自动保存',answer:[]}})
  assert.equal(take('readingExam',input),undefined)
  request(path).reply({...value,practice_result_shoudong:{user_id:99}})
  assert.equal(take('readingExam',input),undefined)
  request(path).reply({...value,test_id:2103})
  assert.equal(take('readingExam',input),undefined)
  request(path).reply(value)
  assert.equal(take('readingExam',{testId:'2102'}),undefined)
  assert.equal(take('readingExam',{...input,testId:'2103'}),undefined)
  assert.equal((await read('readingExam',input)).ai_review,undefined)
  request(path).reply(value)
  request('yuedu-zhenti/v1/submit').reply({})
  assert.equal(take('readingExam',input),undefined)
  assert.equal(take('readingSubmit',input),undefined)
  request('xiezuo-zhenti/v1/test/show/2102').reply({test_id:2102,book_id:21,
    dazuowen:{paper_id:9,content:'Essay',answer:'private'}})
  assert.deepEqual(await read('writingExam',{...input,bookId:21,paperId:9,task:'task2'}),
    {testId:2102,bookId:21,paperId:9,prompt:'Essay',image:null})
})

test('a fetch clone leaves the original body readable and is limited to this origin',async()=>{
  const {window,base,take,read}=productPage()
  const path='zhenti/v1/test/show/2102'
  const options={method:'POST',body:'{}'}
  await window.fetch('https://example.org/api/study/'+path,options)
  assert.equal(take('listeningExam',{testId:'2102'}),undefined)
  const response=await window.fetch(base+path,options)
  assert.equal((await response.json()).values.private,'not projected')
  const paper = await read('listeningExam',{testId:'2102'})
  assert.equal(paper.test_id,2102)
  assert.equal(paper.parts.length,4)
  assert.equal(paper.private,undefined)
})

test('catalog survives SPA navigation and independent scopes cannot supersede each other',async()=>{
  const {request,location,read,take,window,advance}=productPage()
  const mine={s_id:2,scene_type:1,check_data:1}, ielts={...mine,s_id:158}
  const first=request('lexicon/v3/group/list',mine)
  const second=request('lexicon/v3/group/list',ielts)
  location.pathname='/test'
  window.dispatchEvent(new Event('popstate'))
  second.reply([{id:8,type:'lexicon',name:'IELTS'}])
  first.reply([{id:7,type:'lexicon',name:'Mine'}])
  assert.equal(window.__atlasSource.hasDirectory('books',mine),true)
  assert.equal((await read('books',mine))[0].id,7)
  assert.equal((await read('books',ielts))[0].id,8)
  assert.equal(window.__atlasSource.hasDirectory('books',mine),false)
  request('lexicon/v3/group/list',mine).reply({unexpected:true})
  assert.equal(window.__atlasSource.hasDirectory('books',mine),true)
  assert.equal(take('books',mine),undefined)
  assert.equal((await read('account',{fromPage:true})).id,7)
  advance(15001)
  assert.equal(take('account',{fromPage:true}),undefined)
})

test('version and field aliases converge on the original sanitized paper model',async()=>{
  const {request,read,window}=productPage()
  const source=structuredClone(papers.reading)
  const original='yuedu-zhenti/v1/jianya/test/show/2101'
  const input={testId:'2101',fromPage:true}
  request(original).reply(source)
  const baseline=await read('readingExam',input)
  for(const part of source.parts){
    part.questions=part.question
    delete part.question
    for(const group of part.questions){
      group.items=group.list
      delete group.list
      group.private='do-not-export'
      for(const item of group.items){
        item.options=item.option
        delete item.option
        item.ai_analyze='do-not-export'
      }
    }
  }
  request(original.replace('/v1/','/v12/')).reply(null,{responseText:JSON.stringify({status:0,data:source})})
  assert.deepEqual(await read('readingExam',input),baseline)
  assert.deepEqual(JSON.parse(JSON.stringify(window.slot.result.sourceIssues)),[{op:'readingExam',reason:'version'}])
  assert.doesNotMatch(JSON.stringify(window.slot.result),/do-not-export/)
})

test('paper type, account generation and active route must agree, diagnostics contain no payload',()=>{
  const {request,take,window,location,login}=productPage()
  const input={testId:'2101',fromPage:true}
  const path='yuedu-zhenti/v2/jianya/test/show/2101'
  request(path).reply({...papers.listening,private:'sensitive'})
  assert.equal(take('readingExam',input),undefined)
  request('yuedu-zhenti/v2/new-route/show/2101').reply(papers.reading)
  assert.equal(take('readingExam',input),undefined)
  const issues=JSON.parse(JSON.stringify(window.__atlasSource.diagnostic()))
  assert.deepEqual(issues,[{op:'readingExam',reason:'content'},{op:'unknown',reason:'route'}])
  const late=request(path)
  login(8)
  login(7)
  late.reply(papers.reading)
  assert.equal(take('readingExam',input),undefined)
  assert.equal(window.__atlasSource.consumeReset(),true)
  assert.equal(window.__atlasSource.consumeReset(),false)
  request(path).reply(papers.reading)
  location.pathname='/other'
  window.dispatchEvent(new Event('popstate'))
  assert.equal(take('readingExam',input),undefined)
})

test('read-only projections never become training, receipt or progress data',async()=>{
  const {request,take,read}=productPage()
  const body={c_id:12,compact:1,pagesize:9999}
  request('lexicon/v1/list',body).reply({total:1,last_key:'private',existing_id:[3],
    data:[{id:3,g_id:4,c_id:12,word:'test',history:'private'}]})
  assert.equal(take('trainingWords',body),undefined)
  assert.equal(take('words',{...body,compact:0}),undefined)
  assert.deepEqual(await read('words',body),{total:1,data:[{id:3,g_id:4,c_id:12,word:'test'}]})
  request('lexicon/v1/chapter/list',{g_id:4}).reply({chapters:[{list:[]}]})
  assert.equal(take('chapters',{g_id:4}),undefined)
  request('lexicon/v2/chapter/list',{g_id:4}).reply({chapters:[{list:[{id:12,g_id:4,article_duration:7}]}]})
  assert.equal((await read('articleChapters',{g_id:4})).chapters[0].list[0].article_duration,7)
  assert.equal((await read('chapters',{g_id:4})).chapters[0].list[0].article_duration,undefined)
  request('reader/v1/documents/show',{id:7}).reply({annotations:['private']})
  assert.equal(take('readerDocument',{id:7}),undefined)
})

test('jijing suite and part with the same numeric key remain independent',async()=>{
  const {request,read}=productPage()
  const input={testId:'11'}
  const part={...papers.listening.parts[0],paper_id:11,file_url:'part'}
  request('zhenti/v2/jj/test/show/11').reply({parts:[{...part,file_url:'suite'}]})
  request('zhenti/v2/jj/part/show/11').reply(part)
  assert.equal((await read('listeningJijingPart',input)).file_url,'part')
  assert.equal((await read('listeningJijingExam',input)).parts[0].file_url,'suite')
})

test('jijing suite and single part both reject missing transcripts',()=>{
  const {request,take}=productPage()
  const part={...papers.listening.parts[0],paper_id:11,content:[]}
  request('zhenti/v2/jj/test/show/11').reply({parts:[part]})
  request('zhenti/v2/jj/part/show/11').reply(part)
  assert.equal(take('listeningJijingPart',{testId:'11'}),undefined)
  assert.equal(take('listeningJijingExam',{testId:'11'}),undefined)
})

test('speaking, synonyms and paged reading catalogs retain their own scope',async()=>{
  const {request,take,read}=productPage()
  request('kouyu-zhenti/v2/part1/list').reply({list:[{oral_materials_id:7,part_type:1,
    mkt_oral_materials_title:'Sports',practice_results:'private'}]})
  assert.equal(take('speakingPart2',{}),undefined)
  assert.equal((await read('speakingPart1'))[0][0].title,'Sports')
  request('synonym/v2/chapter/list',{book_id:10}).reply({book:{id:10},categories:[]})
  assert.equal(take('synonymChapters',{book_id:11}),undefined)
  assert.equal((await read('synonymChapters',{book_id:10})).book.id,10)
  const scope={subject:'reading',track:'a',book:21,page:2}
  request('reader/v1/documents/list',scope).reply({items:[{id:4,subject:'reading',track:'a',
    book_number:21,version_id:9}],page:2,page_size:1,total:2})
  assert.equal(take('readerCatalog',{...scope,track:'g'}),undefined)
  assert.equal((await read('readerCatalog',scope)).items[0].version_id,9)
})
