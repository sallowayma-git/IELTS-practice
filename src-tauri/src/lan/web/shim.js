/**
 * LAN transport shim: lets the Vue frontend run in a tablet browser.
 *
 * Loaded as a classic script before the app module. Every Tauri command goes
 * to the desktop host over POST /__lan/invoke; channel messages and the two
 * journal events come back over one EventSource (/__lan/events). Inside real
 * Tauri (window.__TAURI_INTERNALS__ present) it does nothing.
 *
 * Rules this file keeps:
 *  - a command is sent once; no retry here, and window.__TAURI__ stays
 *    undefined on purpose (tauri-bridge.js would re-invoke through it and
 *    submit twice);
 *  - nothing here pretends a save happened when the page is hidden.
 */
;(function () {
  if (typeof window === 'undefined' || window.__TAURI_INTERNALS__) return

  var CHANNEL_PREFIX = '__CHANNEL__:'
  var SETTLED_IDLE_MS = 30 * 60 * 1000
  var SETTLED_MAX = 200
  var SWEEP_MS = 60 * 1000
  var RECONNECT_MS = 3000

  var zh = !/^en/i.test((navigator.language || 'zh') + '')
  var text = {
    lostTitle: zh ? '电脑端已收回控制' : 'The computer has taken back control',
    lostBody: zh ? '这台平板已断开。如需继续使用，请重新配对。' : 'This tablet was disconnected. Pair again to keep using it.',
    lostButton: zh ? '重新配对' : 'Pair again',
    reconnecting: zh ? '正在重新连接' : 'Reconnecting',
    unreachable: zh ? '无法连接电脑端' : 'Cannot reach the computer',
    notAvailable: zh ? '该功能请在电脑端使用' : 'Use this on the computer'
  }

  // ---- crypto.randomUUID: plain HTTP is not a secure context ------------------
  if (window.crypto && typeof window.crypto.randomUUID !== 'function' && typeof window.crypto.getRandomValues === 'function') {
    var randomUUID = function () {
      var b = window.crypto.getRandomValues(new Uint8Array(16))
      b[6] = (b[6] & 0x0f) | 0x40
      b[8] = (b[8] & 0x3f) | 0x80
      var h = []
      for (var i = 0; i < 16; i++) h.push((b[i] + 0x100).toString(16).slice(1))
      return h.slice(0, 4).join('') + '-' + h.slice(4, 6).join('') + '-' + h.slice(6, 8).join('') +
        '-' + h.slice(8, 10).join('') + '-' + h.slice(10).join('')
    }
    try {
      Object.defineProperty(window.crypto, 'randomUUID', { value: randomUUID, configurable: true, writable: true })
    } catch (e) {
      try { window.crypto.randomUUID = randomUUID } catch (e2) { /* leave it */ }
    }
  }

  // ---- callback registry ------------------------------------------------------
  var callbacks = new Map()
  // Random start per page load (u32-safe): a stream still running for a previous
  // page of this session can never hit an unrelated callback with the same id.
  var nextCallbackId = 1
  if (window.crypto && typeof window.crypto.getRandomValues === 'function') {
    nextCallbackId = 1 + (window.crypto.getRandomValues(new Uint32Array(1))[0] % 0x7fffffff)
  }
  // Channel callbacks outlive their invoke (streams continue). id -> {inflight, seen}.
  var channels = new Map()

  function transformCallback(callback, once) {
    var id = nextCallbackId++
    callbacks.set(id, function (payload) {
      if (once) callbacks.delete(id)
      return callback && callback(payload)
    })
    return id
  }

  function unregisterCallback(id) {
    callbacks.delete(id)
    channels.delete(id)
  }

  function runCallback(id, payload) {
    var fn = callbacks.get(id)
    if (fn) fn(payload)
  }

  function watchChannel(id) {
    var entry = channels.get(id)
    if (entry) entry.inflight += 1
    else channels.set(id, { inflight: 1, seen: Date.now() })
  }

  function settleChannel(id) {
    var entry = channels.get(id)
    if (!entry) return
    entry.inflight = Math.max(0, entry.inflight - 1)
    entry.seen = Date.now()
  }

  // The server sends no end marker, so a settled channel is dropped once it has
  // been quiet for a long time, or when too many settled ones pile up (oldest first).
  function sweepChannels() {
    var now = Date.now()
    var settled = []
    channels.forEach(function (entry, id) {
      if (entry.inflight > 0) return
      if (now - entry.seen > SETTLED_IDLE_MS) unregisterCallback(id)
      else settled.push([id, entry.seen])
    })
    if (settled.length <= SETTLED_MAX) return
    settled.sort(function (a, b) { return a[1] - b[1] })
    for (var i = 0; i < settled.length - SETTLED_MAX; i++) unregisterCallback(settled[i][0])
  }
  setInterval(sweepChannels, SWEEP_MS)

  // ---- event plugin (local only) ---------------------------------------------
  var listeners = new Map() // eventId -> { event, handler }
  var nextEventId = 1

  function deliverEvent(name, payload) {
    listeners.forEach(function (listener, eventId) {
      if (listener.event === name) runCallback(listener.handler, { event: name, id: eventId, payload: payload })
    })
  }

  function plugin(cmd, args) {
    args = args || {}
    if (cmd === 'plugin:event|listen') {
      var eventId = nextEventId++
      listeners.set(eventId, { event: args.event, handler: args.handler })
      return Promise.resolve(eventId)
    }
    if (cmd === 'plugin:event|unlisten') {
      listeners.delete(args.eventId)
      return Promise.resolve(null)
    }
    return Promise.reject({ code: 'lan.forbidden', message: text.notAvailable, retryable: false })
  }

  // ---- connection state -------------------------------------------------------
  var lost = false
  var hint = null
  var hintOn = false

  function el(tag, css, content) {
    var node = document.createElement(tag)
    node.style.cssText = css
    if (content) node.textContent = content
    return node
  }

  function whenBody(fn) {
    if (document.body) fn()
    else document.addEventListener('DOMContentLoaded', fn, { once: true })
  }

  function setOffline(on) {
    if (lost || on === hintOn) return
    hintOn = on
    whenBody(function () {
      if (!hint) {
        hint = el('div',
          'position:fixed;z-index:2147483000;left:50%;bottom:16px;transform:translateX(-50%);' +
          'padding:6px 14px;border-radius:999px;background:#FFFDF8;color:#46423B;' +
          'border:1px solid rgba(31,29,26,0.18);box-shadow:0 2px 8px rgba(31,29,26,0.12);' +
          'font:13px/1.4 system-ui,"PingFang SC","Microsoft YaHei",sans-serif;pointer-events:none;',
          text.reconnecting + '…')
        hint.setAttribute('role', 'status')
      }
      if (hintOn) document.body.appendChild(hint)
      else if (hint.parentNode) hint.parentNode.removeChild(hint)
    })
  }

  function sessionLost() {
    if (lost) return
    lost = true
    setOffline(false)
    if (hint && hint.parentNode) hint.parentNode.removeChild(hint)
    closeStream()
    whenBody(function () {
      var overlay = el('div',
        'position:fixed;inset:0;z-index:2147483647;display:flex;align-items:center;justify-content:center;' +
        'padding:24px;background:rgba(238,234,225,0.97);color:#1F1D1A;text-align:center;' +
        'font:16px/1.6 system-ui,"PingFang SC","Microsoft YaHei",sans-serif;')
      overlay.setAttribute('role', 'alertdialog')
      var card = el('div', 'max-width:420px;')
      card.appendChild(el('h1', 'margin:0 0 8px;font:600 24px/1.3 "Source Serif 4 Variable",Georgia,"Songti SC",serif;', text.lostTitle))
      card.appendChild(el('p', 'margin:0 0 20px;color:#6E685E;', text.lostBody))
      var button = el('button',
        'padding:10px 22px;border:0;border-radius:10px;background:#CE4B26;color:#fff;font:inherit;cursor:pointer;',
        text.lostButton)
      button.type = 'button'
      button.addEventListener('click', function () { window.location.assign('/pair') })
      card.appendChild(button)
      overlay.appendChild(card)
      document.body.appendChild(overlay)
    })
  }

  function lostError() {
    return { code: 'lan.session-lost', message: text.lostTitle, retryable: false }
  }

  // ---- invoke -----------------------------------------------------------------
  var CHANNEL_RE = /"__CHANNEL__:(\d+)"/g

  function channelIds(body) {
    var ids = []
    var match
    CHANNEL_RE.lastIndex = 0
    while ((match = CHANNEL_RE.exec(body))) ids.push(Number(match[1]))
    return ids
  }

  // Only known reads can be repeated without first reconciling the result.
  var safeReads = new Set([
    'get_app_info', 'list_settings', 'vocab_list', 'vocab_books', 'vocab_book_units',
    'vocab_book_member_ids', 'vocab_book_words', 'vocab_list_metadata', 'vocab_wordbook_answer_summary',
    'vocab_expressions', 'vocab_expression_progress', 'vocab_expression_history', 'vocab_expression_results'
  ])

  function transportError(cmd, code, message) {
    var retryable = safeReads.has(cmd)
    return { code: code, message: message, retryable: retryable,
      context: { errorKind: retryable ? 'temporary' : 'outcome_unknown' } }
  }

  function invoke(cmd, args) {
    if (typeof cmd === 'string' && cmd.indexOf('plugin:') === 0) return plugin(cmd, args)
    if (lost) return Promise.reject(lostError())

    var body
    try {
      // Channel#toJSON yields "__CHANNEL__:<id>", which is what the host expects.
      body = JSON.stringify({ cmd: cmd, args: args == null ? {} : args })
    } catch (error) {
      return Promise.reject({ code: 'lan.bad-args', message: String(error && error.message || error), retryable: false })
    }
    var ids = channelIds(body)
    ids.forEach(watchChannel)
    var done = function () { ids.forEach(settleChannel) }

    return fetch('/__lan/invoke', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: body,
      credentials: 'same-origin'
    }).then(function (response) {
      if (response.status === 401) {
        sessionLost()
        throw lostError()
      }
      if (!response.ok) {
        throw transportError(cmd, 'lan.http', 'HTTP ' + response.status)
      }
      return response.text()
    }).then(function (raw) {
      setOffline(false)
      var envelope
      try {
        envelope = JSON.parse(raw.trim())
      } catch (error) {
        throw transportError(cmd, 'lan.bad-response', text.unreachable)
      }
      if (envelope && envelope.ok) return envelope.value
      throw envelope && typeof envelope === 'object' && 'error' in envelope
        ? envelope.error : transportError(cmd, 'lan.bad-response', text.unreachable)
    }).then(function (value) {
      done()
      return value
    }, function (error) {
      done()
      if (error instanceof TypeError) {
        setOffline(true)
        throw transportError(cmd, 'lan.unreachable', text.unreachable)
      }
      throw error
    })
  }

  // ---- event stream -----------------------------------------------------------
  var source = null
  var reconnectTimer = 0
  var lastEventId = null

  function closeStream() {
    if (reconnectTimer) clearTimeout(reconnectTimer)
    reconnectTimer = 0
    if (source) source.close()
    source = null
  }

  function onStreamMessage(event) {
    // Replays can overlap what was already delivered: ids only move forward.
    var seq = event.lastEventId === '' || event.lastEventId == null ? NaN : Number(event.lastEventId)
    if (seq === seq) {
      if (lastEventId !== null && seq <= lastEventId) return
      lastEventId = seq
    }
    var data
    try { data = JSON.parse(event.data) } catch (error) { return }
    if (!data) return
    if (data.type === 'channel') {
      var entry = channels.get(data.id)
      if (entry) entry.seen = Date.now()
      runCallback(data.id, { index: data.index, message: data.message })
    } else if (data.type === 'event') {
      deliverEvent(data.event, data.payload)
    } else if (data.type === 'revoked') {
      sessionLost()
    }
  }

  // EventSource cannot expose a status code: when it gives up (CLOSED) ask once
  // with fetch whether the session is gone or the network is.
  function probeStream() {
    if (lost) return
    var controller = new AbortController()
    fetch('/__lan/events', { headers: { Accept: 'text/event-stream' }, signal: controller.signal, credentials: 'same-origin' })
      .then(function (response) {
        controller.abort()
        if (response.status === 401) return sessionLost()
        reconnectLater()
      }, function () {
        setOffline(true)
        reconnectLater()
      })
  }

  function reconnectLater() {
    if (lost || reconnectTimer) return
    reconnectTimer = setTimeout(function () {
      reconnectTimer = 0
      openStream()
    }, RECONNECT_MS)
  }

  function openStream() {
    if (lost || typeof EventSource === 'undefined') return
    if (source) source.close()
    source = new EventSource(lastEventId === null ? '/__lan/events' : '/__lan/events?after=' + lastEventId)
    source.onopen = function () { setOffline(false) }
    source.onmessage = onStreamMessage
    source.onerror = function () {
      if (lost) return
      setOffline(true)
      // CONNECTING: the browser retries by itself and resumes with Last-Event-ID.
      if (source && source.readyState === 2) {
        source.close()
        source = null
        probeStream()
      }
    }
  }

  // ---- install ----------------------------------------------------------------
  function convertFileSrc(path, protocol) {
    if (protocol === 'ielts-audio') return '/__lan/audio/' + encodeURIComponent(path)
    return path
  }

  window.__LAN_MODE__ = true
  window.isTauri = true
  window.__TAURI_INTERNALS__ = {
    invoke: invoke,
    transformCallback: transformCallback,
    unregisterCallback: unregisterCallback,
    runCallback: runCallback,
    convertFileSrc: convertFileSrc,
    metadata: {
      currentWindow: { label: 'main' },
      currentWebview: { windowLabel: 'main', label: 'main' }
    }
  }
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
    unregisterListener: function (event, eventId) { listeners.delete(eventId) }
  }

  openStream()
})()
