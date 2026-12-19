/* Pairing page. External script only (CSP). Text is set with textContent. */
(function () {
  'use strict'

  var zh = !/^en/i.test((navigator.language || 'zh') + '')
  var copy = {
    title: zh ? '连接电脑端' : 'Connect to your computer',
    lead: zh
      ? '在电脑端「设置 → 通用 → 平板访问」中查看 6 位配对码，输入后即可使用。'
      : 'Open Settings → General → Tablet access on the computer to see the 6-digit code, and enter it here.',
    label: zh ? '配对码' : 'Pairing code',
    submit: zh ? '连接' : 'Connect',
    working: zh ? '正在等待电脑端保存并交接…' : 'Waiting for the computer to save your work…',
    note: zh
      ? '此连接未加密，请只在你信任的网络（如家里的 Wi-Fi）中使用。'
      : 'This connection is not encrypted. Use it only on a network you trust, such as your home Wi-Fi.',
    short: zh ? '请输入 6 位数字。' : 'Enter the 6 digits.',
    invalid: zh ? '配对码不正确或已更换，请在电脑端查看最新的配对码。' : 'That code is wrong or has changed. Check the current code on the computer.',
    busy: zh ? '电脑端已有一台设备在使用。请先在电脑端收回控制，再重试。' : 'Another device is already connected. Take back control on the computer, then try again.',
    notReady: zh ? '电脑端未完成交接。请先在电脑端处理未保存的内容，再用最新配对码重试。' : 'The computer could not hand over control. Check for unsaved work there, then try the latest pairing code.',
    locked: zh ? '尝试次数过多，已暂时锁定。请稍后再试，或在电脑端重新生成配对码。' : 'Too many attempts. Wait a while, or take back control on the computer to get a new code.',
    unreachable: zh ? '连不上电脑端。请确认平板和电脑在同一个 Wi-Fi，且电脑端应用保持打开。' : 'Cannot reach the computer. Make sure both are on the same Wi-Fi and the app stays open.',
    failed: zh ? '连接失败，请重试。' : 'Connection failed. Please try again.'
  }

  var $ = function (id) { return document.getElementById(id) }
  var form = $('form')
  var code = $('code')
  var submit = $('submit')
  var status = $('status')
  var busy = false

  document.documentElement.lang = zh ? 'zh-CN' : 'en'
  $('title').textContent = copy.title
  $('lead').textContent = copy.lead
  $('label').textContent = copy.label
  submit.textContent = copy.submit
  $('note').textContent = copy.note

  function say(message, kind) {
    status.textContent = message || ''
    if (kind) status.setAttribute('data-kind', kind)
    else status.removeAttribute('data-kind')
  }

  function setBusy(on) {
    busy = on
    submit.disabled = on
    code.disabled = on
  }

  function failure(response) {
    if (response.status === 401) return copy.invalid
    if (response.status === 409) return copy.busy
    if (response.status === 412) return copy.notReady
    if (response.status === 429) return copy.locked
    return copy.failed
  }

  // Resolves true when paired.
  function pair(secret) {
    if (busy) return Promise.resolve(false)
    setBusy(true)
    say(copy.working)
    return fetch('/__lan/pair', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ secret: secret }),
      credentials: 'same-origin'
    }).then(function (response) {
      if (response.ok) {
        location.replace('/')
        return true
      }
      setBusy(false)
      say(failure(response), 'error')
      return false
    }, function () {
      setBusy(false)
      say(copy.unreachable, 'error')
      return false
    }).then(function (paired) {
      if (!paired) code.focus()
      return paired
    })
  }

  form.addEventListener('submit', function (event) {
    event.preventDefault()
    var digits = code.value.replace(/\D/g, '')
    if (digits.length !== 6) {
      say(copy.short, 'error')
      code.focus()
      return
    }
    pair(digits)
  })

  code.addEventListener('input', function () {
    var digits = code.value.replace(/\D/g, '').slice(0, 6)
    if (digits !== code.value) code.value = digits
    if (digits.length === 6) form.requestSubmit ? form.requestSubmit() : pair(digits)
  })

  // A scanned QR code carries the token in the fragment. Take it out of the
  // address bar before anything else so it is not left in history or screenshots.
  function safeDecode(value) {
    try { return decodeURIComponent(value) } catch (error) { return value }
  }

  var token = location.hash.replace(/^#/, '')
  if (token) {
    history.replaceState(null, '', location.pathname + location.search)
    pair(safeDecode(token))
  } else {
    code.focus()
  }
})()
