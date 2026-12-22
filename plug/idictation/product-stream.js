// Installed only in the dedicated product document. No headers, generic IPC,
// persistent storage, or replays. Scope the observation to known read families.
function installIdictationStream() {
  const origin = 'https://www.idictation.cn'
  if (window.top !== window || location.origin !== origin || window.__atlasSource) return
  const limit = 4 * 1024 * 1024
  const family = path => path.replace(/\/v[1-9]\d{0,2}\//, '/v*/')
  const byPath = table => new Map(Object.entries(table).map(([op,path]) => [family(path), op]))
  const routes = byPath(sourceLists)
  const detail = byPath(sourcePapers)
  const entries = new Map()
  const pending = new Map()
  const changed = new Set()
  const excluded = new WeakSet()
  let owner = '', generation = 0, bytes = 0
  let invalidated = false
  const issues = new Map()
  const report = (reason, op = 'unknown') => {
    if (issues.size < 16) issues.set(op + '/' + reason, {op, reason})
  }
  const diagnostic = () => {
    const result = Array.from(issues.values())
    issues.clear()
    return result
  }
  const key = (op, scope) => op + '/' + scope
  const forget = k => {
    const entry = entries.get(k)
    if (!entry) return
    clearTimeout(entry.timer)
    entries.delete(k)
    bytes -= entry.size
  }
  const finish = ticket => {
    if (pending.get(ticket.key) === ticket) pending.delete(ticket.key)
    ticket.resolve()
  }
  const reset = () => {
    generation++
    if (owner) invalidated = true
    pending.forEach(finish)
    entries.forEach((_, k) => forget(k))
    changed.clear()
    owner = ''
    issues.clear()
  }
  const confirm = id => {
    const next = sourceId(id)
    if (!next || (owner && next !== owner)) reset()
    owner = next || ''
  }
  const save = (op, scope, value) => {
    if (!owner || value == null) return
    const size = new TextEncoder().encode(JSON.stringify(value)).length
    if (size > limit) return report('oversize',op)
    const k = key(op,scope)
    forget(k)
    while (entries.size >= 32 || bytes + size > 2 * limit) forget(entries.keys().next().value)
    const ttl = op === 'account' ? 15000 : 90000
    const timer = setTimeout(() => forget(k), ttl)
    entries.set(k, {op, value, size, timer, expires:Date.now()+ttl, page:location.pathname})
    bytes += size
  }
  const take = (op, input) => {
    if (/^\/login(?:\/|$)/.test(location.pathname)) reset()
    if (!owner || pending.has(key('account',''))) return
    if ((op === 'account' || op === 'readingExam') && input.fromPage !== true) return
    const scope = sourceScope(op,input)
    if (scope === null) return
    const k = key(op,scope)
    changed.delete(k)
    const entry = entries.get(k)
    if (!entry) return
    if (Date.now() >= entry.expires || (!sourceDirectories.has(op) && op !== 'account' && entry.page !== location.pathname)) {
      forget(k)
      return
    }
    // Only a short, naturally observed identity may serve read-only checks.
    // All other account checks and every write use a live request.
    if (op !== 'account') forget(k)
    return entry.value
  }
  const wait = async (op, input) => {
    const source = academicCatalogs.includes(op) ? 'combined' : op === 'articleChapters' ? 'chapters' : op
    const ticket = pending.get(key(source,sourceScope(op,input)))
    if (!ticket) return
    let timer
    await Promise.race([ticket.done,new Promise(resolve => { timer = setTimeout(resolve,1200) })])
    clearTimeout(timer)
  }
  const hasDirectory = (op, input) => {
    if (!sourceDirectories.has(op)) return false
    const scope = sourceScope(op,input)
    const source = academicCatalogs.includes(op) ? 'combined' : op === 'articleChapters' ? 'chapters' : op
    return invalidated || !owner || pending.has(key('account','')) || changed.has(key(op,scope))
      || pending.has(key(source,scope)) || entries.get(key(op,scope))?.expires > Date.now()
  }
  const catalog = (value, skip) => {
    for (const op of academicCatalogs) {
      if (op === skip) continue
      const rows = projectIdictationSource(op, value)
      if (rows.length) save(op, '', rows)
    }
  }
  const invalidateReading = () => {
    for (const [k, entry] of entries) if (entry.op === 'readingExam') forget(k)
    for (const ticket of pending.values()) if (ticket.op === 'readingExam') finish(ticket)
  }
  const classify = (method, url) => {
    if (String(method).toUpperCase() !== 'POST') return
    const target = new URL(url, location.href)
    if (target.origin !== origin || !target.pathname.startsWith('/api/study/')) return
    const path = target.pathname
    // v1 reports training completion. Only v2+ is a chapter directory.
    if (path === '/api/study/lexicon/v1/chapter/list') return
    if (/^\/api\/study\/customer\/v\d+\/(?:logout|login)(?:\/|$)/.test(path) && path !== sourceLists.account) reset()
    if (family(path) === family(readingSubmitPath)) invalidateReading()
    if (target.search || target.hash) return
    const match = /^(.+\/)([1-9]\d{0,14})$/.exec(path)
    const op = routes.get(family(path)) || (match && detail.get(family(match[1])))
    if (!op) {
      // A renamed read route is a diagnostic only. Never inspect that body.
      if (/^\/api\/study\/(?:[a-z-]*zhenti|lexicon|synonym|reader)\/v\d+\/[\w/-]*(?:\/list|\/show\/\d+)$/.test(path)) report('route')
      return
    }
    const versionChanged = path !== (match ? sourcePapers[op] + match[2] : sourceLists[op])
    if (versionChanged && op === 'account') return
    return {op, path, id:match?.[2], versionChanged}
  }
  const begin = (request, body) => {
    if (!request) return
    const {op, path, id, versionChanged} = request
    const auth = pending.get(key('account',''))
    if (!owner && op !== 'account' && !auth) return
    let scope = ''
    if (op !== 'account') {
      if (typeof body !== 'string' || body.length > 16384) return
      const params = JSON.parse(body)
      if (!params || Array.isArray(params) || typeof params !== 'object' || params.result != null
          || params.result_id != null || params.class_exam_id || params.action != null) return
      scope = id ?? sourceScope(op,params)
      if (scope === null) return
    }
    const k = key(op,scope)
    if (pending.has(k)) finish(pending.get(k))
    if (pending.size >= 32) finish(pending.values().next().value)
    const ticket = {key:k, op, scope, path, versionChanged, generation, page:location.pathname}
    ticket.done = new Promise(resolve => { ticket.resolve = resolve })
    pending.set(k,ticket)
    for (const name of op === 'combined' ? academicCatalogs : op === 'chapters' ? ['chapters','articleChapters'] : [op]) {
      forget(key(name,scope))
      if (sourceDirectories.has(name)) {
        if (changed.size >= 64) changed.delete(changed.values().next().value)
        changed.add(key(name,scope))
      }
    }
    return ticket
  }
  const current = ticket => ticket.generation === generation && pending.get(ticket.key) === ticket &&
    (sourceDirectories.has(ticket.op) || ticket.page === location.pathname)
  const accept = (ticket, raw) => {
    if (!current(ticket)) return
    const {op,scope} = ticket
    if (!raw || raw.length > limit || new TextEncoder().encode(raw).length > limit) return report('oversize',op)
    const payload = JSON.parse(raw)
    if (payload.status === 401 || (op === 'account' && payload.status !== 0)) reset()
    if (payload.status !== 0) return report('status',op)
    const value = Object.hasOwn(payload,'values') ? payload.values : payload.data
    checkSourceShape(op,value,scope)
    if (ticket.versionChanged) report('version',op)
    if (op === 'account') confirm(value.id)
    if (!owner) return
    if (op === 'combined') return catalog(value)
    if (op === 'readingExam' && [value.practice_result, value.practice_result_shoudong]
        .some(row => row != null && String(row.user_id) !== owner)) return report('identity',op)
    // Resuming a mutable remote draft requires a new read at the point of use.
    if (op === 'readingExam' && value.practice_result?.action === '自动保存') return
    if (op === 'writingExam') {
      const task = row => row && pick(row, ['paper_id','content','img_url','image_url'])
      return save(op, scope, {test_id:value.test_id, book_id:value.book_id,
        xiaozuowen:task(value.xiaozuowen), dazuowen:task(value.dazuowen)})
    }
    if (op === 'chapters' && value.chapters.some(g => g.list.some(row => row.article_duration != null))) {
      save('articleChapters',scope,projectIdictationSource('articleChapters',value))
    }
    save(op,scope,projectIdictationSource(op,value))
  }
  const eligible = (ticket, url, status, type) => {
    if (!current(ticket) || url !== origin + ticket.path) return false
    if (status === 401 || (ticket.op === 'account' && status !== 200)) reset()
    if (status !== 200) { report('status',ticket.op); return false }
    if (!/^application\/(?:[\w.-]+\+)?json(?:\s*;|$)/i.test(type || '')) { report('mime',ticket.op); return false }
    return true
  }
  const observeFetch = async (ticket, response) => {
    if (response.redirected || !eligible(ticket, response.url, response.status, response.headers.get('content-type'))
        || !response.body) return
    if (Number(response.headers.get('content-length')) > limit) return report('oversize',ticket.op)
    const reader = response.clone().body.getReader()
    const decoder = new TextDecoder()
    let raw = '', size = 0
    try {
      for (;;) {
        const {done, value} = await reader.read()
        if (done) break
        size += value.byteLength
        if (size > limit) { reader.cancel().catch(() => {}); return report('oversize',ticket.op) }
        raw += decoder.decode(value, {stream:true})
      }
      accept(ticket, raw + decoder.decode())
    } finally { reader.releaseLock() }
  }
  const fetch = window.fetch
  const failed = (ticket, error) => {
    if (!current(ticket)) return
    if (ticket.op === 'account') reset()
    report(error?.sourceIssue || 'format', ticket.op)
  }
  window.fetch = function(resource, init) {
    const result = fetch.apply(this, arguments)
    try {
      if (!excluded.has(init?.signal)) {
        const ticket = begin(classify(init?.method ?? resource?.method, resource?.url ?? resource), init?.body)
        if (ticket) result.then(response => observeFetch(ticket, response)).catch(error => failed(ticket,error)).finally(() => finish(ticket))
      }
    } catch {}
    return result
  }
  const xhr = XMLHttpRequest.prototype
  const {open, send} = xhr
  const requests = new WeakMap()
  xhr.open = function(method, url) {
    const result = open.apply(this, arguments)
    requests.delete(this)
    try {
      const request = classify(method, url)
      if (request) requests.set(this, request)
    } catch {}
    return result
  }
  xhr.send = function(body) {
    try {
      const ticket = begin(requests.get(this), body)
      if (ticket) this.addEventListener('loadend', () => {
        try {
          if (!eligible(ticket, this.responseURL, this.status, this.getResponseHeader('content-type'))) return
          if (this.responseType === 'json') accept(ticket, JSON.stringify(this.response))
          else if (!this.responseType || this.responseType === 'text') accept(ticket, this.responseText)
        } catch (error) { failed(ticket,error) } finally { finish(ticket) }
      }, {once:true})
    } catch {}
    return send.apply(this, arguments)
  }
  window.addEventListener('pagehide', reset)
  const changePage = () => {
    if (/^\/login(?:\/|$)/.test(location.pathname)) return reset()
    for (const [k, entry] of entries) {
      if (!sourceDirectories.has(entry.op) && entry.op !== 'account' && entry.page !== location.pathname) forget(k)
    }
    for (const ticket of pending.values()) if (!current(ticket)) finish(ticket)
  }
  window.navigation?.addEventListener('currententrychange', changePage)
  window.addEventListener('popstate', changePage)
  Object.defineProperty(window, '__atlasSource', {value:Object.freeze({
    take, wait, confirm, reset, catalog, exclude:signal => excluded.add(signal),
    invalidateReading, diagnostic, hasDirectory, generation:() => generation,
    consumeReset:() => { const changed = invalidated; invalidated = false; return changed },
    requireLiveAccount:() => forget(key('account',''))
  })})
}
