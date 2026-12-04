(function () {
  'use strict';
  if (window.__listeningBridgeGetState) return;

  var TAG = '[ListeningBridge]';
  var HOST_MESSAGE_SOURCE = 'exam_host';
  var diagnostics;
  try { diagnostics = window.AppPracticeDiagnostics?.create('listening'); } catch (_) { }

  function deriveParentOriginFromReferrer() {
    try {
      if (!window.document || !window.document.referrer) return '';
      var parsed = new URL(window.document.referrer, window.location.href);
      // Chromium: file URL.origin is "file://", postMessage event.origin is "null".
      if (parsed.protocol === 'file:') return '';
      if (!parsed.origin || parsed.origin === 'null' || parsed.origin === 'file://') return '';
      return parsed.origin;
    } catch (e) {
      return '';
    }
  }

  var state = {
    sessionId: null,
    examId: null,
    suiteSessionId: null,
    startTime: Date.now(),
    initialized: false,
    completed: false,
    reviewMode: false,
    readOnly: false,
    lastReplaySignature: '',
    parentWindow: null,
    expectedParentOrigin: deriveParentOriginFromReferrer(),
    parentOrigin: '',
    parentOriginIsOpaque: false,
    windowSessionToken: '',
    initRequestTimer: null,
    initRequestAttempts: 0,
    pendingCompletion: null,
    pendingCompletions: Object.create(null),
    completedCompletions: Object.create(null)
  };

  function log() {
    var args = [TAG];
    for (var i = 0; i < arguments.length; i++) args.push(arguments[i]);
    console.log.apply(console, args);
  }

  function warn() {
    var args = [TAG];
    for (var i = 0; i < arguments.length; i++) args.push(arguments[i]);
    console.warn.apply(console, args);
  }

  function findParentWindow() {
    if (window.opener && typeof window.opener.postMessage === 'function') {
      return window.opener;
    }
    if (window.parent && window.parent !== window && typeof window.parent.postMessage === 'function') {
      return window.parent;
    }
    return null;
  }

  function normalizeSuiteId(value) {
    var text = String(value == null ? '' : value).trim();
    return text && text.length <= 180 ? text : '';
  }

  function createSubmissionId(suiteId) {
    var normalizedSuiteId = normalizeSuiteId(suiteId);
    var suiteToken = normalizedSuiteId
      ? normalizedSuiteId.replace(/[^A-Za-z0-9_.:-]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 80)
      : '';
    var suitePrefix = normalizedSuiteId ? (suiteToken || 'suite') + '-' : '';
    try {
      if (window.crypto && typeof window.crypto.randomUUID === 'function') {
        return 'listening-submit-' + suitePrefix + window.crypto.randomUUID();
      }
      if (window.crypto && typeof window.crypto.getRandomValues === 'function') {
        var bytes = new Uint8Array(16);
        window.crypto.getRandomValues(bytes);
        return 'listening-submit-' + suitePrefix + Array.prototype.map.call(bytes, function (byte) {
          return byte.toString(16).padStart(2, '0');
        }).join('');
      }
    } catch (_) {}
    return 'listening-submit-' + suitePrefix + Date.now() + '-' + Math.random().toString(36).slice(2);
  }

  function sendMessage(type, data) {
    var pw = state.parentWindow || findParentWindow();
    if (!pw) {
      warn('无法 send message — no parent window');
      return false;
    }
    try {
      var targetOrigin = state.parentOrigin && state.parentOrigin !== 'null'
        ? state.parentOrigin
        : (state.expectedParentOrigin || (window.location.protocol === 'file:' ? '*' : ''));
      if (!targetOrigin) {
        warn('无法 send message — trusted parent origin is unavailable');
        return false;
      }
      var secureData = Object.assign({}, data || {}, {
        windowSessionToken: state.windowSessionToken || null
      });
      try { secureData.diagnosticCorrelation = diagnostics?.correlation(data && data.submissionId); } catch (_) { }
      pw.postMessage({ type: type, data: secureData, source: 'listening_record_bridge', timestamp: Date.now() }, targetOrigin);
      return true;
    } catch (e) {
      warn('postMessage failed:', e);
      return false;
    }
  }

  function buildSessionReadyPayload(status) {
    return {
      sessionId: state.sessionId,
      examId: state.examId,
      suiteSessionId: state.suiteSessionId,
      status: status || (state.initialized ? 'ready' : 'bootstrapped'),
      initialized: !!state.initialized,
      readyState: state.initialized ? 'initialized' : 'bootstrapped',
      pageType: 'listening',
      type: 'listening',
      url: window.location && window.location.href || '',
      title: window.document && window.document.title || '',
      source: 'listening_record_bridge',
      protocolVersion: 2
    };
  }

  function sendSessionReady(status) {
    return sendMessage('SESSION_READY', buildSessionReadyPayload(status));
  }

  function sendInitRequest(reason) {
    return sendMessage('REQUEST_INIT', {
      sessionId: state.sessionId,
      examId: state.examId,
      suiteSessionId: state.suiteSessionId,
      reason: reason || 'init_required',
      initialized: !!state.initialized,
      pageType: 'listening',
      type: 'listening',
      source: 'listening_record_bridge',
      protocolVersion: 2
    });
  }

  function stopInitRequestLoop() {
    if (state.initRequestTimer) {
      clearInterval(state.initRequestTimer);
      state.initRequestTimer = null;
    }
  }

  function startInitRequestLoop() {
    if (state.initialized || state.initRequestTimer) return;
    if (!state.parentWindow && !findParentWindow()) return;

    state.initRequestAttempts = 0;
    var tick = function () {
      if (state.initialized) {
        stopInitRequestLoop();
        return;
      }
      state.initRequestAttempts++;
      sendInitRequest(state.initRequestAttempts === 1 ? 'bootstrap' : 'retry');
      if (state.initRequestAttempts >= 20) {
        stopInitRequestLoop();
      }
    };

    tick();
    state.initRequestTimer = setInterval(tick, 500);
  }

  function cssAttr(s) {
    return String(s || '').replace(/\\/g, '\\\\').replace(/"/g, '\\"');
  }

  function completionKeyForSuite(suiteId) {
    var normalized = normalizeSuiteId(suiteId);
    return normalized ? 'suite:' + normalized : 'default';
  }

  function syncLegacyCompletionState() {
    var pendingKeys = Object.keys(state.pendingCompletions);
    state.pendingCompletion = state.pendingCompletions.default
      || (pendingKeys.length ? state.pendingCompletions[pendingKeys[0]] : null);
    state.completed = Object.keys(state.completedCompletions).length > 0;
  }

  function isCompletionSettled(completionKey) {
    return !!state.completedCompletions[completionKey || 'default'];
  }

  function findSuiteContainer(doc, suiteId) {
    var normalized = normalizeSuiteId(suiteId);
    if (!doc || !normalized) return null;
    var container = null;
    try {
      container = doc.querySelector('[data-suite-id="' + cssAttr(normalized) + '"]');
    } catch (_) {}
    if (!container && typeof doc.getElementById === 'function') {
      container = doc.getElementById(normalized);
      if (!container) {
        var setMatch = normalized.match(/^set(.+)$/i);
        if (setMatch) container = doc.getElementById('page-test' + setMatch[1]);
      }
    }
    return container;
  }

  function suiteIdFromElement(element) {
    var node = element;
    while (node && node !== window.document) {
      if (node.dataset) {
        var direct = normalizeSuiteId(node.dataset.submitSuite || node.dataset.suiteId);
        if (direct) return direct;
      }
      var nodeId = normalizeSuiteId(node.id);
      if (nodeId) {
        var testPageMatch = nodeId.match(/^page-test(.+)$/i);
        if (testPageMatch) return normalizeSuiteId('set' + testPageMatch[1]);
        try {
          if (node.classList
            && (node.classList.contains('test-page') || node.classList.contains('suite-container'))) {
            return nodeId;
          }
        } catch (_) {}
      }
      node = node.parentNode;
    }
    return '';
  }

  function resolveCompletionSuiteId(options, element) {
    options = options || {};
    var explicit = normalizeSuiteId(options.suiteId);
    if (explicit) return explicit;
    var fromElement = suiteIdFromElement(element);
    if (fromElement) return fromElement;
    var doc = window.document;
    if (!doc || typeof doc.querySelector !== 'function') return '';
    try {
      var active = doc.querySelector(
        '.test-page.active[data-suite-id], [data-suite-id].active, .test-page.active, .suite-container.active'
      );
      return suiteIdFromElement(active);
    } catch (_) {
      return '';
    }
  }

  function countSuiteContainers(doc) {
    if (!doc || typeof doc.querySelectorAll !== 'function') return 0;
    var selectors = ['[data-suite-id]', '.test-page', '.suite-container', '.pill[data-target^="page-test"]'];
    for (var i = 0; i < selectors.length; i++) {
      try {
        var count = doc.querySelectorAll(selectors[i]).length;
        if (count) return count;
      } catch (_) {}
    }
    return 0;
  }

  function getText(node) {
    return String(node && node.textContent || '').replace(/\s+/g, ' ').trim();
  }

  function cleanAnswer(text) {
    var value = String(text || '').replace(/\s+/g, ' ').trim();
    if (!value) return '';
    if (/^(?:No Answer|未作答|[-—–]+)$/i.test(value)) return '';
    return value;
  }

  function normalizeComparableAnswer(text) {
    var v = String(text || '').trim().toLowerCase();
    v = v.replace(/^['"]+|['"]+$/g, '');
    v = v.replace(/[-—–]/g, ' ');
    v = v.replace(/\s+/g, ' ').trim();
    return v;
  }

  function compareAnswersSimple(userAnswer, correctAnswer) {
    if (window.AnswerMatchCore && typeof window.AnswerMatchCore.compareAnswers === 'function') {
      try {
        var result = window.AnswerMatchCore.compareAnswers(userAnswer, correctAnswer);
        if (result === true) return true;
        if (result === false) return false;
      } catch (e) {}
    }
    var nu = normalizeComparableAnswer(userAnswer);
    var nc = normalizeComparableAnswer(correctAnswer);
    if (!nu || !nc) return false;
    return nu === nc;
  }

  function toTimestampMs(value, fallback) {
    var numeric = Number(value);
    if (isFinite(numeric) && numeric > 0) return numeric;
    var parsed = Date.parse(value);
    if (isFinite(parsed) && parsed > 0) return parsed;
    return fallback;
  }

  function normalizeAcceptedAnswers(value, mode) {
    var values = Array.isArray(value) ? value.slice() : [value];
    var splitPattern = mode === 'multiple' ? /[|,;]+/ : /\|+/;
    var result = [];
    for (var i = 0; i < values.length; i++) {
      var raw = values[i];
      if (raw == null) continue;
      var parts = String(raw).split(splitPattern);
      for (var j = 0; j < parts.length; j++) {
        var item = String(parts[j] || '').trim();
        if (item) result.push(item);
      }
    }
    return result;
  }

  function formatCorrectAnswer(value, mode) {
    var answers = normalizeAcceptedAnswers(value, mode);
    if (mode === 'multiple') return answers.join(', ');
    return answers.join(' / ');
  }

  function compareAgainstAccepted(userAnswer, correctValue, mode) {
    var accepted = normalizeAcceptedAnswers(correctValue, mode);
    if (!accepted.length) return false;
    for (var i = 0; i < accepted.length; i++) {
      if (compareAnswersSimple(userAnswer, accepted[i])) return true;
    }
    return false;
  }

  function makeDetail(question, userAnswer, correctAnswer, isCorrect, acceptedAnswers) {
    var accepted = Array.isArray(acceptedAnswers)
      ? acceptedAnswers.map(function (value) { return String(value || '').trim(); }).filter(Boolean)
      : [];
    var canonical = accepted[0] || String(correctAnswer || '').trim();
    return {
      question: question,
      userAnswer: userAnswer,
      correctAnswer: correctAnswer,
      acceptedAnswers: accepted,
      canonicalAnswer: canonical,
      isCorrect: !!isCorrect
    };
  }

  function arraysEqualSet(a, b) {
    if (a.length !== b.length) return false;
    var sortedA = a.slice().sort();
    var sortedB = b.slice().sort();
    for (var i = 0; i < sortedA.length; i++) {
      if (sortedA[i] !== sortedB[i]) return false;
    }
    return true;
  }

  function normalizeQuestionLabel(rawQuestion, fallbackIndex) {
    var raw = String(rawQuestion != null ? rawQuestion : '').replace(/\s+/g, ' ').trim();
    if (!raw) return String((fallbackIndex || 0) + 1);
    var explicitKey = raw.match(/[（(]\s*(q?\d{1,3}(?:\s*[-–—_]\s*\d{1,3})?)\s*[）)]/i);
    if (explicitKey) {
      return explicitKey[1].replace(/\s+/g, '').replace(/^Q/, 'q');
    }
    raw = raw.replace(/^questions?\s*/i, '').replace(/^q\s*/i, '');
    var range = raw.match(/(\d{1,3})(?:\s*[-–—_]\s*(\d{1,3}))?/);
    if (range) {
      return range[2] ? range[1] + '-' + range[2] : range[1];
    }
    return raw.replace(/^q/i, '');
  }

  function toQuestionKey(rawQuestion, fallbackIndex) {
    var label = normalizeQuestionLabel(rawQuestion, fallbackIndex);
    if (!label) return 'q' + ((fallbackIndex || 0) + 1);
    return /^q/i.test(label) ? label.replace(/^Q/, 'q') : 'q' + label;
  }

  function detectSource(examId) {
    if (!examId || typeof examId !== 'string') return 'other';
    var low = examId.toLowerCase();
    if (low.indexOf('p1') >= 0 || low.indexOf('part1') >= 0 || low.indexOf('part-1') >= 0) return 'p1';
    if (low.indexOf('p4') >= 0 || low.indexOf('part4') >= 0 || low.indexOf('part-4') >= 0) return 'p4';
    if (window.spellingErrorCollector && typeof window.spellingErrorCollector.detectSource === 'function') {
      return window.spellingErrorCollector.detectSource(examId);
    }
    return 'other';
  }

  function parseTableRows(doc, selector, options) {
    options = options || {};
    var rows = Array.prototype.slice.call(doc.querySelectorAll(selector));
    var validRows = rows.filter(function (row) {
      return row.querySelectorAll('td').length >= 3;
    });
    if (!validRows.length) return [];

    return validRows.map(function (row) {
      var cells = row.querySelectorAll('td');
      var question = getText(cells[0]);
      var userAnswer = cleanAnswer(getText(cells[1]));
      var correctAnswer = cleanAnswer(getText(cells[2]));
      var resultCell = cells.length >= 4 ? cells[3] : null;
      var resultText = getText(resultCell);
      var resultClass = String(resultCell && resultCell.className || '');
      var sameAnswer = !!userAnswer && normalizeComparableAnswer(userAnswer) === normalizeComparableAnswer(correctAnswer);
      var isCorrect = sameAnswer;
      if (!isCorrect && resultCell && options.checker) {
        isCorrect = options.checker(resultText, resultClass, resultCell);
      }
      return makeDetail(question, userAnswer, correctAnswer, isCorrect, normalizeAcceptedAnswers(correctAnswer, 'text'));
    });
  }

  function parseResultsFromDocument(doc) {
    var s1 = parseTableRows(doc, '.results-table tbody tr, .results-table tr', {
      checker: function (t) { return /correct/i.test(t) && !/incorrect/i.test(t); }
    });
    if (s1.length) return s1;

    var s2 = parseTableRows(doc, '.result-table tr', {
      checker: function (t, c) {
        return ((/correct|right/i.test(t) && !/incorrect|wrong/i.test(t))
          || /res-correct|ans-correct|correct/i.test(c)
          || /^(?:✓|✔|\u2713|\u2714)$/u.test(t));
      }
    });
    if (s2.length) return s2;

    var s3 = parseTableRows(doc, '.review-table tr');
    if (s3.length) return s3;

    var s4 = parseTableRows(doc, '.ans-table tbody tr, .ans-table tr');
    if (s4.length) return s4;

    var s5 = parseTableRows(doc, '.feedback .grade-report tr', {
      checker: function (t, c, cell) {
        var styleColor = String(cell && cell.style && cell.style.color || '').trim().toLowerCase();
        return ((/correct|right|✓|✔|\u2713|\u2714/i.test(t))
          || /correct/i.test(c)
          || styleColor === 'green'
          || styleColor === 'rgb(0, 128, 0)'
          || (cell && cell.matches && cell.matches('[style*="green" i]')))
          && !/incorrect|wrong/i.test(t);
      }
    });
    if (s5.length) return s5;

    var reviewItems = Array.prototype.slice.call(doc.querySelectorAll('#reviewList .rvItem'));
    if (reviewItems.length) {
      return reviewItems.map(function (item) {
        var question = getText(item.querySelector('.rvQ'));
        var rows = item.querySelectorAll('.rvRow');
        var userBadge = rows[0] && rows[0].querySelector('span:last-child');
        var correctBadge = rows[1] && rows[1].querySelector('span:last-child');
        var userAnswer = cleanAnswer(getText(userBadge));
        var correctAnswer = cleanAnswer(getText(correctBadge));
        var isCorrect = !!userBadge && userBadge.classList.contains('badge') && !userBadge.classList.contains('bad');
        return makeDetail(question, userAnswer, correctAnswer, isCorrect, normalizeAcceptedAnswers(correctAnswer, 'text'));
      });
    }

    return [];
  }

  function parseObjectLiteral(text, startIndex, label) {
    label = label || 'inline';
    if (startIndex >= text.length) return null;
    try {
      if (!window.SafeObjectLiteralParser || typeof window.SafeObjectLiteralParser.parseAt !== 'function') {
        throw new Error('SafeObjectLiteralParser is unavailable');
      }
      return window.SafeObjectLiteralParser.parseAt(text, startIndex).value;
    } catch (e) {
      warn('parseObjectLiteral failed for', label, e);
      return null;
    }
  }

  function readInlineAnswerConfig(doc) {
    var scripts = Array.prototype.slice.call(doc.scripts || []);

    for (var si = 0; si < scripts.length; si++) {
      var text = scripts[si].textContent || '';
      var configMatch = text.match(/\b(?:const|let|var)\s+(?:CONFIG_DATA|CONFIG)\s*=/);
      if (configMatch) {
        var config = parseObjectLiteral(text, configMatch.index + configMatch[0].length, 'inline CONFIG');
        if (config && (config.answerKey || config.answers)) {
          return {
            answerKey: config.answerKey || null,
            answers: config.answers || null,
            questionList: config.questionList || config.questionIds || config.questions || config.qs || []
          };
        }
      }
    }

    var answerKey = null;
    var questionList = null;
    try {
      if (typeof ANSWER_KEY !== 'undefined') answerKey = ANSWER_KEY;
      if (typeof QUESTION_LIST !== 'undefined') questionList = QUESTION_LIST;
    } catch (e) {}
    try {
      if (!answerKey && window.ANSWER_KEY) answerKey = window.ANSWER_KEY;
      if (!questionList && window.QUESTION_LIST) questionList = window.QUESTION_LIST;
    } catch (e) {}
    try {
      var rootConfig = window.CONFIG_DATA || window.CONFIG;
      if (rootConfig && typeof rootConfig === 'object') {
        if (!answerKey && rootConfig.answerKey) answerKey = rootConfig.answerKey;
        if (!questionList && rootConfig.questionList) questionList = rootConfig.questionList;
      }
    } catch (e) {}
    if (answerKey) {
      return { answerKey: answerKey, answers: null, questionList: questionList || [] };
    }

    try {
      var globalAnswers = window.correctAnswers;
      if (globalAnswers && typeof globalAnswers === 'object') {
        return { answerKey: null, answers: globalAnswers, questionList: questionList || [] };
      }
    } catch (e) {}

    for (var ai = 0; ai < scripts.length; ai++) {
      var script = scripts[ai];
      var src = String(script && script.src || '');
      text = script && script.textContent || '';
      if (/listeningRecordBridge\.js/i.test(src) || /__listeningBridgeComplete|ListeningBridge/.test(text)) {
        continue;
      }

      var akIndex = text.search(/\banswerKey\s*:/);
      if (akIndex >= 0) {
        var ak = parseObjectLiteral(text, akIndex + 'answerKey:'.length, 'inline answerKey');
        if (ak) return { answerKey: ak, answers: null, questionList: [] };
      }
      var ansIndex = text.search(/\banswers\s*:/);
      if (ansIndex >= 0) {
        var ans = parseObjectLiteral(text, ansIndex + 'answers:'.length, 'inline answers');
        if (ans) return { answerKey: null, answers: ans, questionList: [] };
      }
    }

    return null;
  }

  function getAnswerInputValue(doc, question, correctAnswer, sourceKey) {
    var directName = 'q' + question;
    var rawSourceName = String(sourceKey || '');
    var sourceInputs = rawSourceName ? Array.prototype.slice.call(doc.querySelectorAll('[name="' + cssAttr(rawSourceName) + '"]')) : [];
    var directInputs = Array.prototype.slice.call(doc.querySelectorAll('[name="' + cssAttr(directName) + '"]'));
    var sourceDataInputs = rawSourceName ? Array.prototype.slice.call(doc.querySelectorAll('[data-q="' + cssAttr(rawSourceName) + '"]')) : [];
    var questionDataInputs = question ? Array.prototype.slice.call(doc.querySelectorAll('[data-q="' + cssAttr(question) + '"], [data-q="' + cssAttr(directName) + '"]')) : [];
    var multipleName = (question === '11' || question === '12') ? 'q11_12' : '';
    var multipleInputs = multipleName ? Array.prototype.slice.call(doc.querySelectorAll('[name="' + cssAttr(multipleName) + '"]')) : [];
    var inputs = sourceInputs.length
      ? sourceInputs
      : (directInputs.length
        ? directInputs
        : (sourceDataInputs.length
          ? sourceDataInputs
          : (questionDataInputs.length ? questionDataInputs : multipleInputs)));
    if (!inputs.length) return '';

    var first = inputs[0];
    if (first.type === 'checkbox' || first.type === 'radio') {
      var checked = inputs.filter(function (el) { return el.checked; }).map(function (el) { return String(el.value || '').trim(); }).filter(Boolean);
      if (first.type === 'checkbox') {
        var correct = String(correctAnswer != null ? correctAnswer : '').trim();
        if (correct && checked.indexOf(correct) >= 0) return correct;
        return checked.join(', ');
      }
      return checked[0] || '';
    }
    return String(first.value || '').trim();
  }

  function getSlotAnswerValue(doc, question, sourceKey) {
    var selectors = [
      '.match-slot[data-q="' + cssAttr(question) + '"] .tag',
      '.match-slot[data-q="' + cssAttr(sourceKey) + '"] .tag',
      '.flow-slot[data-q="' + cssAttr(question) + '"] .tag',
      '.flow-slot[data-q="' + cssAttr(sourceKey) + '"] .tag',
      '.map-slot[data-q="' + cssAttr(question) + '"] .tag',
      '.map-slot[data-q="' + cssAttr(sourceKey) + '"] .tag',
      '[data-q="' + cssAttr(question) + '"] .tag',
      '[data-q="' + cssAttr(sourceKey) + '"] .tag'
    ];
    for (var i = 0; i < selectors.length; i++) {
      var slot = doc.querySelector(selectors[i]);
      var value = String(slot && slot.dataset && slot.dataset.value || slot && slot.textContent || '').trim();
      if (value) return value;
    }
    return '';
  }

  function isMultipleAnswerControl(doc, question, sourceKey) {
    if (!doc) return false;
    var names = [];
    if (sourceKey) names.push(String(sourceKey));
    if (question) names.push('q' + String(question).replace(/-/g, '_'));
    for (var i = 0; i < names.length; i++) {
      var inputs = Array.prototype.slice.call(doc.querySelectorAll('[name="' + cssAttr(names[i]) + '"]'));
      if (inputs.some(function (el) { return el && el.type === 'checkbox'; })) return true;
    }
    return /(?:_|-)/.test(String(sourceKey || question || ''));
  }

  function flattenAnswerKey(answerKey) {
    if (!answerKey || typeof answerKey !== 'object') return [];
    var sections = ['multiple', 'text', 'single', 'matching', 'map', 'flow', 'flowChart'];
    var flattened = [];
    for (var si = 0; si < sections.length; si++) {
      var type = sections[si];
      var group = answerKey[type];
      if (!group || typeof group !== 'object') continue;
      var keys = Object.keys(group);
      for (var ki = 0; ki < keys.length; ki++) {
        flattened.push({ type: type, key: keys[ki], value: group[keys[ki]] });
      }
    }
    if (!flattened.length) {
      var allKeys = Object.keys(answerKey);
      for (var ai = 0; ai < allKeys.length; ai++) {
        var k = allKeys[ai];
        var v = answerKey[k];
        if (v && typeof v === 'object' && !Array.isArray(v)) continue;
        flattened.push({ type: Array.isArray(v) ? 'auto' : 'text', key: k, value: v });
      }
    }
    return flattened;
  }

  function buildDetailsFromAnswerKey(doc, answerKey) {
    if (!doc) return [];
    return flattenAnswerKey(answerKey).map(function (entry) {
      var type = entry.type;
      var key = entry.key;
      var value = entry.value;
      var question = String(key || '').replace(/^q/i, '').replace(/_/g, '-');
      if (!question) return null;
      if (type === 'auto') {
        type = isMultipleAnswerControl(doc, question, key) ? 'multiple' : 'text';
      }

      var acceptedAnswers = normalizeAcceptedAnswers(value, type);
      var correctAnswer = formatCorrectAnswer(value, type);

      var userAnswer;
      if (type === 'matching' || type === 'flow' || type === 'flowChart' || type === 'map') {
        userAnswer = getSlotAnswerValue(doc, question, key);
      } else {
        userAnswer = getAnswerInputValue(doc, question, correctAnswer, key);
      }

      var isCorrect;
      if (type === 'multiple') {
        var userTokens = String(userAnswer || '').split(',').map(normalizeComparableAnswer).filter(Boolean).sort();
        var correctTokens = acceptedAnswers.map(normalizeComparableAnswer).filter(Boolean).sort();
        isCorrect = arraysEqualSet(userTokens, correctTokens);
      } else {
        isCorrect = compareAgainstAccepted(userAnswer, value, type);
      }

      return makeDetail(question, userAnswer, correctAnswer, isCorrect, acceptedAnswers);
    }).filter(Boolean).sort(function (a, b) {
      return parseInt(a.question, 10) - parseInt(b.question, 10) || a.question.localeCompare(b.question, undefined, { numeric: true });
    });
  }

  function buildDetailsFromSimpleAnswers(doc, answers) {
    if (!doc || !answers || typeof answers !== 'object') return [];
    var entries = Array.isArray(answers)
      ? answers.map(function (value, index) { return { key: 'q' + (index + 1), value: value }; })
      : Object.keys(answers).map(function (key) { return { key: key, value: answers[key] }; });
    return entries.map(function (entry) {
      var key = entry.key;
      var rawAnswer = entry.value;
      if (rawAnswer == null) return null;
      var question = String(key || '').replace(/^q/i, '');
      if (!question) return null;
      var correctAnswer = formatCorrectAnswer(rawAnswer, 'text');
      var acceptedAnswers = normalizeAcceptedAnswers(rawAnswer, 'text');
      var userAnswer = getAnswerInputValue(doc, question, correctAnswer, key);
      var isCorrect = compareAgainstAccepted(userAnswer, rawAnswer, 'text');
      return makeDetail(question, userAnswer, correctAnswer, isCorrect, acceptedAnswers);
    }).filter(Boolean).sort(function (a, b) {
      return parseInt(a.question, 10) - parseInt(b.question, 10) || a.question.localeCompare(b.question, undefined, { numeric: true });
    });
  }

  function buildDetailsFromInlineConfig(doc) {
    var config = readInlineAnswerConfig(doc);
    if (!config) return [];
    var fromAnswerKey = buildDetailsFromAnswerKey(doc, config.answerKey);
    if (fromAnswerKey.length) return fromAnswerKey;
    return buildDetailsFromSimpleAnswers(doc, config.answers);
  }

  function buildDetailsFromAppState(win) {
    var app = win && win.App;
    var config = app && app.config;
    var answerKey = config && config.answerKey;
    var questionList = Array.isArray(config && config.questionList) ? config.questionList : [];
    if (!answerKey || !questionList.length) return [];
    var doc = win.document;

    return questionList.map(function (rawNum) {
      var qNum = String(rawNum != null ? rawNum : '').trim();
      if (!qNum) return null;
      var qKey = qNum.indexOf('-') >= 0 ? 'q' + qNum.replace(/-/g, '_') : 'q' + qNum;

      if (answerKey.multiple && Array.isArray(answerKey.multiple[qKey])) {
        var userAnswers = Array.prototype.slice.call(doc.querySelectorAll('[name="' + cssAttr(qKey) + '"]:checked')).map(function (el) { return String(el.value || '').trim(); }).filter(Boolean).sort();
        var correctAnswers = Array.prototype.slice.call(answerKey.multiple[qKey]).map(function (v) { return String(v || '').trim(); }).filter(Boolean).sort();
        var nu = userAnswers.map(normalizeComparableAnswer).filter(Boolean).sort();
        var nc = correctAnswers.map(normalizeComparableAnswer).filter(Boolean).sort();
        return makeDetail(qNum, userAnswers.join(', '), correctAnswers.join(', '), arraysEqualSet(nu, nc), correctAnswers);
      }

      if (answerKey.text && answerKey.text[qKey] != null) {
        var textInput = doc.querySelector('[name="' + cssAttr(qKey) + '"]');
        var userAnswer = String(textInput && textInput.value || '').trim();
        var correctAnswer = formatCorrectAnswer(answerKey.text[qKey], 'text');
        return makeDetail(qNum, userAnswer, correctAnswer, compareAgainstAccepted(userAnswer, answerKey.text[qKey], 'text'), normalizeAcceptedAnswers(answerKey.text[qKey], 'text'));
      }

      if (answerKey.single && answerKey.single[qKey] != null) {
        var checkedEl = doc.querySelector('[name="' + cssAttr(qKey) + '"]:checked');
        var ua = checkedEl ? String(checkedEl.value || '').trim() : '';
        var ca = formatCorrectAnswer(answerKey.single[qKey], 'single');
        return makeDetail(qNum, ua, ca, compareAgainstAccepted(ua, answerKey.single[qKey], 'single'), normalizeAcceptedAnswers(answerKey.single[qKey], 'single'));
      }

      if (answerKey.matching && answerKey.matching[qKey] != null) {
        var mUA = getSlotAnswerValue(doc, qNum, qKey);
        var mCA = formatCorrectAnswer(answerKey.matching[qKey], 'matching');
        return makeDetail(qNum, mUA, mCA, compareAgainstAccepted(mUA, answerKey.matching[qKey], 'matching'), normalizeAcceptedAnswers(answerKey.matching[qKey], 'matching'));
      }

      if (answerKey.flow && answerKey.flow[qKey] != null) {
        var fUA = getSlotAnswerValue(doc, qNum, qKey);
        var fCA = formatCorrectAnswer(answerKey.flow[qKey], 'flow');
        return makeDetail(qNum, fUA, fCA, compareAgainstAccepted(fUA, answerKey.flow[qKey], 'flow'), normalizeAcceptedAnswers(answerKey.flow[qKey], 'flow'));
      }

      if (answerKey.flowChart && answerKey.flowChart[qKey] != null) {
        var fcUA = getSlotAnswerValue(doc, qNum, qKey);
        var fcCA = formatCorrectAnswer(answerKey.flowChart[qKey], 'flowChart');
        return makeDetail(qNum, fcUA, fcCA, compareAgainstAccepted(fcUA, answerKey.flowChart[qKey], 'flowChart'), normalizeAcceptedAnswers(answerKey.flowChart[qKey], 'flowChart'));
      }

      if (answerKey.map && answerKey.map[qKey] != null) {
        var mapUA = getSlotAnswerValue(doc, qNum, qKey);
        var mapCA = formatCorrectAnswer(answerKey.map[qKey], 'map');
        return makeDetail(qNum, mapUA, mapCA, compareAgainstAccepted(mapUA, answerKey.map[qKey], 'map'), normalizeAcceptedAnswers(answerKey.map[qKey], 'map'));
      }

      return null;
    }).filter(Boolean);
  }

  function extractAttemptDetails(win, options) {
    options = options || {};
    var allowGenerated = !!options.allowGenerated;
    var doc = win && win.document;
    if (!doc) return [];
    var suiteId = normalizeSuiteId(options.suiteId);
    var suiteContainer = findSuiteContainer(doc, suiteId);
    var extractionRoot = suiteContainer || doc;

    var s1 = parseResultsFromDocument(extractionRoot);
    if (s1.length) return s1;

    var app = win.App;
    var isReviewing = !!(app && app.state && (app.state.isReviewing || app.state.review));

    if ((allowGenerated || isReviewing) && app && typeof app.generateResultsTable === 'function') {
      try {
        var html = app.generateResultsTable();
        var tempDiv = document.createElement('div');
        tempDiv.innerHTML = html;
        var s2 = parseResultsFromDocument(tempDiv);
        if (s2.length) return s2;
      } catch (e) {
        warn('parseResultsFromHtml failed:', e);
      }
    }

    if (isReviewing) {
      var s3 = buildDetailsFromAppState(win);
      if (s3.length) return s3;
    }

    if (allowGenerated || isReviewing) {
      var s4 = buildDetailsFromInlineConfig(doc);
      if (s4.length) return s4;
    }

    return [];
  }

  function hasReviewArtifacts(doc) {
    if (!doc) return false;
    return !!doc.querySelector('.results-table, .result-table, .review-table, .ans-table, .feedback .grade-report, #reviewList');
  }

  function buildBridgePayload(details, context) {
    context = context || {};
    var contentSuiteId = normalizeSuiteId(context.suiteId);
    var totalSuites = Math.max(0, Number(context.totalSuites) || 0);
    var answers = {};
    var correctAnswers = {};
    var answerComparison = {};
    var answerDetails = {};
    var correct = 0;
    var total = details.length;

    for (var i = 0; i < details.length; i++) {
      var d = details[i];
      var qId = toQuestionKey(d.question, i);
      answers[qId] = d.userAnswer;
      correctAnswers[qId] = d.correctAnswer;
      answerComparison[qId] = {
        questionId: qId,
        userAnswer: d.userAnswer,
        correctAnswer: d.correctAnswer,
        acceptedAnswers: Array.isArray(d.acceptedAnswers) ? d.acceptedAnswers.slice() : undefined,
        canonicalAnswer: d.canonicalAnswer || d.correctAnswer,
        isCorrect: d.isCorrect
      };
      answerDetails[qId] = {
        questionId: qId,
        question: d.question,
        userAnswer: d.userAnswer,
        correctAnswer: d.correctAnswer,
        acceptedAnswers: Array.isArray(d.acceptedAnswers) ? d.acceptedAnswers.slice() : undefined,
        canonicalAnswer: d.canonicalAnswer || d.correctAnswer,
        isCorrect: d.isCorrect
      };
      if (d.isCorrect) correct++;
    }

    var accuracy = total > 0 ? correct / total : 0;
    var percentage = Math.round(accuracy * 100);

    var spellingErrors = [];
    try {
      var collector = window.spellingErrorCollector;
      if (collector && typeof collector.detectErrors === 'function') {
        spellingErrors = collector.detectErrors(answerComparison, contentSuiteId || state.suiteSessionId, state.examId);
      }
    } catch (e) {
      warn('spelling error detection failed:', e);
    }

    var endTimeMs = Date.now();
    var startTimeMs = toTimestampMs(state.startTime, endTimeMs);
    var durationSec = Math.max(0, Math.round((endTimeMs - startTimeMs) / 1000));

    var payload = {
      examId: state.examId,
      sessionId: state.sessionId,
      suiteSessionId: state.suiteSessionId,
      startTime: startTimeMs,
      endTime: endTimeMs,
      duration: durationSec,
      answers: answers,
      correctAnswers: correctAnswers,
      answerComparison: answerComparison,
      answerDetails: answerDetails,
      scoreInfo: {
        correct: correct,
        total: total,
        accuracy: accuracy,
        percentage: percentage,
        source: 'listening_record_bridge',
        details: answerDetails
      },
      spellingErrors: spellingErrors,
      practiceType: 'listening',
      type: 'listening',
      pageType: 'listening',
      metadata: {
        type: 'listening',
        examType: 'listening',
        source: 'listening_record_bridge',
        suiteId: contentSuiteId || null,
        totalSuites: totalSuites || null
      }
    };
    if (contentSuiteId) payload.suiteId = contentSuiteId;
    if (totalSuites) payload.totalSuites = totalSuites;
    if (typeof context.noteText === 'string') payload.noteText = context.noteText;
    return payload;
  }

  function sendPendingCompletion(reason, completionKey) {
    if (state.reviewMode || state.readOnly) return false;
    var key = completionKey || 'default';
    var pending = state.pendingCompletions[key];
    if (!pending || isCompletionSettled(key)) return false;
    if (!state.initialized || !state.windowSessionToken) {
      sendInitRequest(reason || 'complete_before_init');
      return false;
    }
    if (!pending.payload) {
      pending.payload = buildBridgePayload(pending.details, pending);
      pending.payload.submissionId = pending.submissionId;
    }
    diagnostics?.watch(pending.submissionId, function retryOriginalCompletion() {
      if (state.pendingCompletions[key] !== pending) return false;
      return sendPendingCompletion('manual_retry', key);
    });
    log(
      'sending PRACTICE_COMPLETE, submissionId=' + pending.submissionId
      + ' correct=' + pending.payload.scoreInfo.correct + '/' + pending.payload.scoreInfo.total
    );
    var delivered = sendMessage('PRACTICE_COMPLETE', pending.payload);
    if (!delivered) diagnostics?.failure('PRACTICE_CHANNEL_TIMEOUT', 'submit', 'unconfirmed', pending.submissionId);
    return delivered;
  }

  function onComplete(options) {
    if (resetAwaitingNative) return false;
    if (state.reviewMode || state.readOnly) {
      log('review/readOnly mode active, skipping PRACTICE_COMPLETE');
      return false;
    }
    options = Object.assign({}, options || {});
    var suiteId = resolveCompletionSuiteId(options);
    if (suiteId) options.suiteId = suiteId;
    var completionKey = completionKeyForSuite(suiteId);
    if (suiteId) diagnostics?.step('suite-navigation', 'started');
    if (isCompletionSettled(completionKey)) {
      log('already completed, skipping key=' + completionKey);
      return true;
    }
    var existingPending = state.pendingCompletions[completionKey];
    if (existingPending) {
      sendPendingCompletion('completion_retry', completionKey);
      scheduleCompletionRetries(existingPending.options || options);
      return true;
    }

    var allowGenerated = !!options.allowGenerated;
    var details = extractAttemptDetails(window, options);
    if (!details.length && !allowGenerated) {
      var app = window.App;
      var isReviewing = !!(app && app.state && (app.state.isReviewing || app.state.review));
      var reviewRoot = findSuiteContainer(window.document, suiteId) || window.document;
      if (isReviewing || hasReviewArtifacts(reviewRoot)) {
        details = extractAttemptDetails(window, Object.assign({}, options, { allowGenerated: true }));
      }
    }
    if (!details.length) {
      diagnostics?.step('submit', 'cancelled');
      warn('no details extracted, cannot complete');
      return false;
    }

    var noteEl = window.document && typeof window.document.getElementById === 'function'
      ? window.document.getElementById('notes-textarea') : null;
    state.pendingCompletions[completionKey] = {
      completionKey: completionKey,
      suiteId: suiteId || null,
      totalSuites: suiteId ? countSuiteContainers(window.document) : 0,
      submissionId: createSubmissionId(suiteId),
      details: details,
      noteText: noteEl && typeof noteEl.value === 'string' ? noteEl.value : undefined,
      options: Object.assign({}, options),
      payload: null
    };
    syncLegacyCompletionState();
    diagnostics?.watch(state.pendingCompletions[completionKey].submissionId, function retryPendingCompletion() {
      return sendPendingCompletion('manual_retry', completionKey);
    });
    sendPendingCompletion(state.initialized ? 'completion_created' : 'complete_before_init', completionKey);
    scheduleCompletionRetries(options);
    return true;
  }

  var practiceRestart = null;
  var resetAwaitingNative = false;
  function finishPracticeRestart(success) {
    if (!practiceRestart) return;
    var restart = practiceRestart;
    practiceRestart = null;
    clearTimeout(restart.timeout);
    restart.resolve(success);
  }

  function requestRestartAfterSave() {
    if (!practiceRestart || practiceRestart.previousSessionId || !isCompletionSettled('default')) return;
    resetAwaitingNative = true;
    practiceRestart.previousSessionId = state.sessionId;
    if (!sendMessage('PRACTICE_RESET_REQUEST', {
      reason: 'listening-retry',
      examId: state.examId,
      sessionId: state.sessionId,
      submissionId: state.completedCompletions.default.submissionId
    })) finishPracticeRestart(false);
  }

  function restartPractice() {
    if (state.reviewMode || state.readOnly) return Promise.resolve(false);
    if (!state.parentWindow || state.suiteSessionId || resolveCompletionSuiteId({})) return Promise.resolve(true);
    // A native Finish may still have its capture queued. Preserve those answers
    // before allowing a reset to clear the form.
    if (!resetAwaitingNative && completionDebounceTimers.default && !onComplete(completionDebounceOptions.default)) {
      return Promise.resolve(false);
    }
    if (!state.pendingCompletions.default && !isCompletionSettled('default')) return Promise.resolve(true);
    if (practiceRestart) return practiceRestart.promise;
    var restart = { previousSessionId: null };
    restart.promise = new Promise(function (resolve) {
      restart.resolve = resolve;
      restart.timeout = setTimeout(function () { finishPracticeRestart(false); }, 10000);
    });
    practiceRestart = restart;
    if (state.pendingCompletions.default) onComplete({ allowGenerated: true });
    requestRestartAfterSave();
    return restart.promise;
  }

  var completionDebounceTimers = Object.create(null);
  var completionDebounceOptions = Object.create(null);
  var completionRetryTimers = Object.create(null);
  function clearCompletionRetryTimers(completionKey) {
    var key = completionKey || 'default';
    var timers = completionRetryTimers[key] || [];
    for (var i = 0; i < timers.length; i++) {
      clearTimeout(timers[i]);
    }
    delete completionRetryTimers[key];
  }

  function scheduleCompletionRetries(options) {
    options = Object.assign({}, options || {});
    var suiteId = resolveCompletionSuiteId(options);
    if (suiteId) options.suiteId = suiteId;
    var completionKey = completionKeyForSuite(suiteId);
    clearCompletionRetryTimers(completionKey);
    completionRetryTimers[completionKey] = [];
    var retryDelays = [400, 1200, 2500];
    for (var i = 0; i < retryDelays.length; i++) {
      (function (delay) {
        completionRetryTimers[completionKey].push(setTimeout(function () {
          if (isCompletionSettled(completionKey)) return;
          if (state.pendingCompletions[completionKey]) sendPendingCompletion('completion_timeout', completionKey);
          else onComplete(options || {});
        }, delay));
      })(retryDelays[i]);
    }
  }

  function debouncedOnComplete(delay, options) {
    if (state.reviewMode || state.readOnly || resetAwaitingNative) return;
    options = Object.assign({}, options || {});
    var suiteId = resolveCompletionSuiteId(options);
    if (suiteId) options.suiteId = suiteId;
    var completionKey = completionKeyForSuite(suiteId);
    if (isCompletionSettled(completionKey) || (practiceRestart && completionKey === 'default')) return;
    if (completionDebounceTimers[completionKey]) clearTimeout(completionDebounceTimers[completionKey]);
    completionDebounceOptions[completionKey] = options;
    completionDebounceTimers[completionKey] = setTimeout(function () {
      delete completionDebounceTimers[completionKey];
      var runOptions = completionDebounceOptions[completionKey] || {};
      delete completionDebounceOptions[completionKey];
      if (!onComplete(runOptions)) {
        scheduleCompletionRetries(runOptions);
      }
    }, delay || 300);
  }

  function hookAppFinish() {
    var app = window.App;
    hookPracticeReset(app, 'resetTest');
    hookPracticeReset(window, 'resetTest');
    if (app) {
      var methods = ['finishTest', 'gradeAnswers', 'enterReviewMode', 'finishSuite'];
      for (var mi = 0; mi < methods.length; mi++) {
        var method = methods[mi];
        if (typeof app[method] === 'function') {
          (function (m) {
            var original = app[m];
            if (original._bridgeOriginal) return;
            app[m] = function () {
              if (state.reviewMode || state.readOnly) return false;
              var suiteId = m === 'finishSuite' ? normalizeSuiteId(arguments[0]) : '';
              var result = original.apply(this, arguments);
              debouncedOnComplete(500, {
                allowGenerated: true,
                suiteId: suiteId || resolveCompletionSuiteId({})
              });
              return result;
            };
            app[m]._bridgeOriginal = original;
          })(method);
        }
      }
      app.__listeningBridgeHooked = methods.every(function (methodName) {
        return typeof app[methodName] !== 'function' || !!app[methodName]._bridgeOriginal;
      });
    }

    if (typeof window.finishTest === 'function') {
      var origWindowFinish = window.finishTest;
      if (!origWindowFinish._bridgeOriginal) {
        window.finishTest = function () {
          if (state.reviewMode || state.readOnly) return false;
          var result = origWindowFinish.apply(this, arguments);
          debouncedOnComplete(500, { allowGenerated: true });
          return result;
        };
        window.finishTest._bridgeOriginal = origWindowFinish;
      }
    }

    if (typeof window.gradeAnswers === 'function') {
      var origGrade = window.gradeAnswers;
      if (!origGrade._bridgeOriginal) {
        window.gradeAnswers = function () {
          if (state.reviewMode || state.readOnly) return false;
          var result = origGrade.apply(this, arguments);
          debouncedOnComplete(500, { allowGenerated: true });
          return result;
        };
        window.gradeAnswers._bridgeOriginal = origGrade;
      }
    }
  }

  function hookPracticeReset(owner, name) {
    var original = owner && owner[name];
    if (typeof original !== 'function' || original._bridgeResetOriginal) return;
    var pendingReset = null;
    owner[name] = function () {
      if (pendingReset) return pendingReset;
      var receiver = this;
      var args = arguments;
      if (state.reviewMode || state.readOnly) return false;
      if (!state.pendingCompletions.default && !isCompletionSettled('default') && !completionDebounceTimers.default) {
        var result = original.apply(receiver, args);
        confirmNativeReset(result);
        return result;
      }
      pendingReset = restartPractice().then(function (ready) {
        if (ready) return Promise.resolve(original.apply(receiver, args)).then(function (result) {
          confirmNativeReset(result);
          return result;
        });
        warn('Reset deferred: the previous save or new session is not confirmed');
        return false;
      }).finally(function () {
        pendingReset = null;
      });
      return pendingReset;
    };
    owner[name]._bridgeResetOriginal = original;
  }

  function confirmNativeReset(result) {
    // Cancelled/failed resets and late INIT replies must not make old result
    // DOM eligible for a new completion. Keep the fence until reset succeeds.
    var appState = window.App && window.App.state;
    if (result !== false && (appState ? appState.isReviewing === false : !hasReviewArtifacts(window.document))) {
      resetAwaitingNative = false;
    }
  }

  function hookButtonReset() {
    var replayingClick = false;
    var pendingClick = false;
    window.document.addEventListener('click', function (event) {
      var button = event.target && event.target.closest && event.target.closest(
        '#clear-btn, #reset-btn, #resetBtn, [data-action="reset"], button[type="reset"], input[type="reset"]'
      );
      if (!button || replayingClick) return;
      if (!state.reviewMode && !state.readOnly && !state.pendingCompletions.default
        && !isCompletionSettled('default') && !completionDebounceTimers.default && !resetAwaitingNative) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      if (state.reviewMode || state.readOnly || pendingClick) return;
      pendingClick = true;
      // Also gates native handlers which close over resetTest rather than App.resetTest.
      restartPractice().then(function (ready) {
        if (!ready || !button.isConnected) return;
        replayingClick = true;
        try { button.click(); confirmNativeReset(); } finally { replayingClick = false; }
      }).finally(function () {
        pendingClick = false;
      });
    }, true);
  }

  function areCoreFinishHooksReady() {
    var appMethods = ['finishTest', 'gradeAnswers', 'enterReviewMode', 'finishSuite'];
    var appHookTargets = window.App ? appMethods.filter(function (methodName) {
      return typeof window.App[methodName] === 'function';
    }) : [];
    var hasHookTarget = !!(
      appHookTargets.length
      || typeof window.finishTest === 'function'
      || typeof window.gradeAnswers === 'function'
    );
    if (!hasHookTarget) return false;
    var appReady = appHookTargets.every(function (methodName) {
      return !!window.App[methodName]._bridgeOriginal;
    });
    var finishReady = (typeof window.finishTest !== 'function') || !!window.finishTest._bridgeOriginal;
    var gradeReady = (typeof window.gradeAnswers !== 'function') || !!window.gradeAnswers._bridgeOriginal;
    return appReady && finishReady && gradeReady;
  }

  function startHookSync() {
    var attempts = 0;
    var maxAttempts = 60; // ~30s
    var timer = setInterval(function () {
      attempts++;
      hookAppFinish();
      if (areCoreFinishHooksReady() || attempts >= maxAttempts) {
        clearInterval(timer);
      }
    }, 500);
  }

  function hookButtonFinish() {
    var doc = window.document;
    if (doc.__listeningBridgeFinishDelegated) return;
    doc.__listeningBridgeFinishDelegated = true;
    var finishPattern = /\b(?:finish|submit|check(?:\s+answers?)?|review|grade|score)\b|完成|提交|交卷|查看答案|批改|评分/i;
    var actionNamePattern = /(?:^|[\s_-])(?:finish|submit|check|review|grade)(?:[\s_-]|$)|(?:finish|submit|check|review|grade)[\s_-]*(?:btn|button)|(?:btn|button)[\s_-]*(?:finish|submit|check|review|grade)/i;

    function readAttr(node, name) {
      if (!node || typeof node.getAttribute !== 'function') return '';
      return String(node.getAttribute(name) || '');
    }

    function isActionCandidate(node) {
      if (!node || node === doc || node === doc.documentElement) return false;
      var tag = String(node.tagName || '').toLowerCase();
      if (tag === 'button' || tag === 'a') return true;
      if (tag === 'input' && /^(?:button|submit)$/i.test(String(node.type || ''))) return true;
      if (String(readAttr(node, 'role')).toLowerCase() === 'button') return true;
      if (readAttr(node, 'onclick') || typeof node.onclick === 'function') return true;
      if (readAttr(node, 'data-action') || readAttr(node, 'data-submit') || readAttr(node, 'data-testid')) return true;
      return actionNamePattern.test([node.id, node.className, node.name].map(function (value) {
        return String(value || '');
      }).join(' '));
    }

    function isFinishLikeElement(el) {
      var node = el;
      while (node && node !== doc && node !== doc.documentElement) {
        if (isActionCandidate(node)) {
          var haystack = [
            node.id,
            node.className,
            node.name,
            node.value,
            readAttr(node, 'data-action'),
            readAttr(node, 'data-submit'),
            readAttr(node, 'data-testid'),
            readAttr(node, 'aria-label'),
            readAttr(node, 'title'),
            readAttr(node, 'onclick'),
            getText(node)
          ].map(function (value) { return String(value || ''); }).join(' ');
          if (finishPattern.test(haystack)) {
            return node;
          }
        }
        node = node.parentNode;
      }
      return null;
    }

    var buttonSelectors = [
      '.finish-btn', '#finish-btn', '#finishBtn', '[data-action="finish"]',
      '.submit-btn', '#submit-btn', '#submitBtn', '[data-action="submit"]',
      '.check-btn', '#check-btn', '[data-action="check"]',
      '.review-btn', '#review-btn', '[data-action="review"]',
      'button.finish', 'button.submit', 'button.check-answers'
    ];

    for (var i = 0; i < buttonSelectors.length; i++) {
      var btns = doc.querySelectorAll(buttonSelectors[i]);
      for (var j = 0; j < btns.length; j++) {
        btns[j].addEventListener('click', function (event) {
          debouncedOnComplete(800, {
            allowGenerated: true,
            suiteId: resolveCompletionSuiteId({}, event && (event.currentTarget || event.target))
          });
        });
      }
    }

    function formHasFinishControl(form) {
      if (!form || typeof form.querySelectorAll !== 'function') return false;
      var controls = form.querySelectorAll('button, input[type="submit"], input[type="button"], a, [role="button"], [onclick], [data-action], [data-submit]');
      for (var i = 0; i < controls.length; i++) {
        if (isFinishLikeElement(controls[i])) return true;
      }
      return false;
    }

    function queueFinishCompletion(event) {
      var finishElement = isFinishLikeElement(event && event.target);
      if (finishElement) {
        debouncedOnComplete(800, {
          allowGenerated: true,
          suiteId: resolveCompletionSuiteId({}, finishElement)
        });
      }
    }

    doc.addEventListener('click', queueFinishCompletion, true);
    doc.addEventListener('pointerup', queueFinishCompletion, true);
    doc.addEventListener('touchend', queueFinishCompletion, true);
    doc.addEventListener('submit', function (event) {
      var submitter = event && event.submitter;
      var form = event && event.target;
      if (isFinishLikeElement(submitter) || isFinishLikeElement(form) || formHasFinishControl(form)) {
        debouncedOnComplete(500, {
          allowGenerated: true,
          suiteId: resolveCompletionSuiteId({}, submitter || form)
        });
      }
    }, true);
    doc.addEventListener('keydown', function (event) {
      var key = event && (event.key || event.code);
      if (key !== 'Enter' && key !== ' ' && key !== 'Space' && key !== 'Spacebar') return;
      var target = (event && event.target) || doc.activeElement;
      if (isFinishLikeElement(target)) {
        debouncedOnComplete(500, {
          allowGenerated: true,
          suiteId: resolveCompletionSuiteId({}, target)
        });
      }
    }, true);
  }

  function hookMutationObserver() {
    var doc = window.document;
    if (!doc.body) return;
    if (typeof MutationObserver === 'undefined') return;

    var reviewSelectors = '.results-table, .result-table, .review-table, .ans-table, .feedback .grade-report, #reviewList';
    var observer = new MutationObserver(function () {
      var reviewElements = Array.prototype.slice.call(doc.querySelectorAll(reviewSelectors));
      var queued = Object.create(null);
      for (var i = 0; i < reviewElements.length; i++) {
        var suiteId = suiteIdFromElement(reviewElements[i]);
        var completionKey = completionKeyForSuite(suiteId);
        if (!queued[completionKey] && !isCompletionSettled(completionKey)) {
          queued[completionKey] = true;
          debouncedOnComplete(1500, { allowGenerated: false, suiteId: suiteId || null });
        }
      }
    });
    observer.observe(doc.body, { childList: true, subtree: true });
  }

  function isAuthenticatedHostEvent(event, data, payload) {
    if (!state.parentWindow || event.source !== state.parentWindow || data.source !== HOST_MESSAGE_SOURCE) return false;
    var incomingOrigin = typeof event.origin === 'string' ? event.origin : '';
    if (state.parentOriginIsOpaque ? incomingOrigin !== 'null' : (!state.parentOrigin || incomingOrigin !== state.parentOrigin)) return false;
    if (!payload || !state.windowSessionToken || String(payload.windowSessionToken || '') !== String(state.windowSessionToken || '')) return false;
    return true;
  }

  function clearAllPendingCompletionsForReview() {
    Object.keys(completionDebounceTimers).forEach(function (k) {
      clearTimeout(completionDebounceTimers[k]);
      delete completionDebounceTimers[k];
      delete completionDebounceOptions[k];
    });
    Object.keys(completionRetryTimers).forEach(function (k) {
      clearCompletionRetryTimers(k);
    });
    state.pendingCompletions = Object.create(null);
    syncLegacyCompletionState();
  }

  function replayKeys(question) {
    var q = String(question).replace(/^q/i, '').replace(/_/g, '-');
    return ['q' + q.replace(/-/g, '_'), 'q' + q, q.replace(/-/g, '_'), q, 'Q' + q];
  }

  function replayValue(map, question) {
    var keys = replayKeys(question);
    for (var i = 0; i < keys.length; i++) {
      if (map && Object.prototype.hasOwnProperty.call(map, keys[i])) return map[keys[i]];
    }
    return undefined;
  }

  function replayAnswer(entry, question) {
    var answer = replayValue(entry.answers, question);
    if (answer !== undefined) return answer; // An explicit blank is an answer.
    var comparison = replayValue(entry.answerComparison, question);
    var fallback = comparison && comparison.userAnswer;
    return /^(?:未作答|unanswered)$/i.test(String(fallback || '').trim()) ? '' : (fallback == null ? '' : fallback);
  }

  function replayLetters(value) {
    return (Array.isArray(value) ? value : String(value == null ? '' : value).split(/[\s,;/、]+/))
      .map(function (v) { return String(v).trim().toUpperCase(); }).filter(function (v) { return /^[A-Z]$/.test(v); });
  }

  function replayControlQuestion(el) {
    // Legacy collectors accept data-q as well as name; unrelated DOM ids or
    // names must not hide a valid question identifier.
    return [el.name, el.getAttribute('data-q'), el.id].find(function (key) {
      return /^q?\d+(?:[_-]\d+)?$/i.test(key || '');
    }) || '';
  }

  function applyListeningReplay(payload) {
    var doc = window.document;
    var entry = payload && payload.entry;
    if (!entry || typeof entry !== 'object' || !doc || typeof doc.querySelectorAll !== 'function') return false;
    var root = (doc.getElementById && doc.getElementById('questionsPage')) || doc;
    Array.prototype.forEach.call(root.querySelectorAll('input[type="text"], input:not([type]), textarea:not(#notes-textarea), select'), function (el) {
      var key = replayControlQuestion(el);
      if (!/^q?\d+$/i.test(key)) return;
      var value = replayAnswer(entry, key);
      el.value = Array.isArray(value) ? value.join(', ') : String(value == null ? '' : value);
      if (el.tagName === 'SELECT') el.disabled = true;
      else el.readOnly = true;
    });
    Array.prototype.forEach.call(root.querySelectorAll('input[type="radio"], input[type="checkbox"]'), function (el) {
      var key = replayControlQuestion(el);
      var pair = key.match(/^q?(\d+)[_-](\d+)$/i);
      var value;
      if (pair) {
        // Prefer the saved group as a whole. Never union it with stale aliases.
        value = replayValue(entry.answers, key);
        if (value === undefined) {
          var first = replayValue(entry.answers, pair[1]);
          var second = replayValue(entry.answers, pair[2]);
          if (first !== undefined || second !== undefined) value = replayLetters(first).concat(replayLetters(second));
          else {
            var group = replayValue(entry.answerComparison, key);
            value = group ? group.userAnswer : replayLetters(replayAnswer(entry, pair[1])).concat(replayLetters(replayAnswer(entry, pair[2])));
          }
        }
      } else {
        if (!/^q?\d+$/i.test(key)) return;
        value = replayAnswer(entry, key);
      }
      el.checked = replayLetters(value).indexOf(String(el.value || '').trim().toUpperCase()) >= 0;
      el.disabled = true;
    });
    var notes = doc.getElementById && doc.getElementById('notes-textarea');
    if (notes) {
      notes.value = typeof entry.noteText === 'string' ? entry.noteText : '';
      notes.readOnly = true;
      var notesButton = doc.getElementById('toggle-notes-btn');
      if (notesButton) {
        notesButton.dataset.hasSavedNotes = String(Boolean(notes.value.trim()));
        notesButton.textContent = notes.value.trim() ? 'Notes •' : 'Notes';
      }
    }
    Array.prototype.forEach.call(doc.querySelectorAll('#finish-btn, #submit-btn, #clear-btn, #reset-btn, [data-action="reset"], [data-action="submit"]'), function (el) {
      el.disabled = true;
    });

    // Host already normalizes historical records. This transient view is the
    // only extra representation; no native submit, regrade or storage write.
    var questions = new Set();
    [entry.answers, entry.answerComparison, entry.correctAnswerMap || entry.correctAnswers].forEach(function (map) {
      Object.keys(map || {}).forEach(function (key) {
        var q = key.replace(/^q/i, '').replace(/_/g, '-');
        if (/^\d+(?:-\d+)?$/.test(q)) questions.add(q);
      });
    });
    var rows = Array.from(questions).filter(function (q) {
      var pair = q.split('-');
      // A saved group selection supplements the two scored rows; it is not
      // a third question. Old records with only a group row still render it.
      return pair.length !== 2 || !pair.every(function (part) { return questions.has(part); });
    }).sort(function (a, b) { return parseInt(a, 10) - parseInt(b, 10); }).map(function (q) {
      var comparison = replayValue(entry.answerComparison, q) || {};
      var correct = comparison.correctAnswer;
      if (correct == null) correct = replayValue(entry.correctAnswerMap || entry.correctAnswers, q);
      return { q: q, userAnswer: replayAnswer(entry, q), correctAnswer: correct == null ? '' : correct,
        isCorrect: typeof comparison.isCorrect === 'boolean' ? comparison.isCorrect : null };
    });
    if (!rows.length) return false;
    var result = { rows: rows, scoreInfo: entry.scoreInfo || {} };
    var host = doc.getElementById && doc.getElementById('results-table-host');
    if (!host) {
      host = doc.getElementById && doc.getElementById('listening-replay-results');
      if (!host && doc.body) {
        host = doc.createElement('section');
        host.id = 'listening-replay-results';
        doc.body.appendChild(host);
      }
    }
    if (host) {
      host.textContent = '';
      var title = doc.createElement('h3');
      title.textContent = '历史原卷复盘 · 只读';
      host.appendChild(title);
      var table = doc.createElement('table');
      table.className = 'results-table';
      var body = doc.createElement('tbody');
      rows.forEach(function (row) {
        var tr = doc.createElement('tr');
        [row.q, row.userAnswer, row.correctAnswer, row.isCorrect === null ? '未保存判分' : (row.isCorrect ? '✓' : '✗')].forEach(function (value) {
          var cell = doc.createElement('td');
          cell.textContent = Array.isArray(value) ? value.join(', ') : String(value == null ? '' : value);
          tr.appendChild(cell);
        });
        body.appendChild(tr);
        Array.prototype.forEach.call(doc.querySelectorAll('.q-nav-item[data-qnum="' + row.q + '"]'), function (nav) {
          nav.classList.toggle('correct', row.isCorrect === true);
          nav.classList.toggle('incorrect', row.isCorrect === false);
        });
      });
      table.appendChild(body);
      host.appendChild(table);
      var card = doc.getElementById('results-card');
      if (card) card.classList.add('show');
    }
    if (window.App && window.App.state) window.App.state.isReviewing = true;
    var studio = window.__listeningReviewStudio;
    if (studio && typeof studio.applyReplayRecord === 'function') return studio.applyReplayRecord(payload, result) === true;
    return Boolean(host);
  }

  function applyListeningReviewContext(context) {
    var doc = window.document;
    if (!state.reviewMode || !doc.body || !context.reviewSessionId
      || String(context.examId || '') !== String(state.examId || '')) return;
    var index = context.currentIndex;
    var total = context.total;
    if (!Number.isInteger(index) || !Number.isInteger(total) || index < 0 || index >= total) return;
    var nav = doc.getElementById('listening-review-nav');
    if (!nav) {
      nav = doc.createElement('nav');
      nav.id = 'listening-review-nav';
      nav.setAttribute('aria-label', '历史套题导航');
      doc.body.insertBefore(nav, doc.body.firstChild);
    }
    nav.hidden = total <= 1;
    nav.textContent = '';
    var label = doc.createElement('span');
    label.textContent = '历史条目 ' + (index + 1) + ' / ' + total + ' · ' + (context.title || state.examId);
    nav.appendChild(label);
    ['prev', 'next'].forEach(function (direction) {
      var button = doc.createElement('button');
      var targetIndex = index + (direction === 'prev' ? -1 : 1);
      button.type = 'button';
      button.dataset.reviewNav = direction;
      button.textContent = direction === 'prev' ? '上一条' : '下一条';
      button.disabled = targetIndex < 0 || targetIndex >= total
        || !(direction === 'prev' ? context.canPrev : context.canNext);
      button.addEventListener('click', function () {
        if (button.disabled || !state.reviewMode) return;
        // An absolute index makes repeated clicks on the same rendered entry
        // idempotent. Navigation carries no editable answers or annotations.
        sendMessage('REVIEW_NAVIGATE', {
          examId: state.examId,
          sessionId: state.sessionId,
          reviewSessionId: context.reviewSessionId,
          currentIndex: index,
          targetIndex: targetIndex
        });
      });
      nav.appendChild(button);
    });
  }

  function initMessageListener() {
    window.addEventListener('message', function (event) {
      if (!event || !event.data) return;
      var data = event.data;
      if (data.type === 'IELTS_DIAGNOSTIC_V1') return;
      var type = data.type;

      if (type === 'INIT_SESSION' || type === 'init_exam_session') {
        var payload = data.data || data;
        if (!state.parentWindow || event.source !== state.parentWindow || data.source !== HOST_MESSAGE_SOURCE) return;
        var incomingOrigin = typeof event.origin === 'string' ? event.origin : '';
        var declaredOrigin = typeof payload.parentOrigin === 'string' ? payload.parentOrigin : '';
        var incomingToken = typeof payload.windowSessionToken === 'string' ? payload.windowSessionToken.trim() : '';
        if (!incomingToken) return;
        var expectedParentOrigin = state.expectedParentOrigin
          && state.expectedParentOrigin !== 'file://'
          && String(state.expectedParentOrigin).indexOf('file:') !== 0
          ? state.expectedParentOrigin
          : '';
        if (expectedParentOrigin) {
          if (incomingOrigin !== expectedParentOrigin || declaredOrigin !== expectedParentOrigin) return;
          state.parentOrigin = expectedParentOrigin;
          state.parentOriginIsOpaque = false;
        } else if (window.location.protocol === 'file:') {
          var trustedFileOrigin = incomingOrigin === 'null'
            && (declaredOrigin === 'null' || declaredOrigin === '' || declaredOrigin === 'file://');
          if (!trustedFileOrigin) return;
          state.parentOrigin = 'null';
          state.parentOriginIsOpaque = true;
        } else {
          var trustedWebOrigin = !!incomingOrigin
            && incomingOrigin !== 'null'
            && incomingOrigin !== 'file://'
            && declaredOrigin === incomingOrigin;
          if (!trustedWebOrigin) return;
          state.parentOrigin = incomingOrigin;
          state.parentOriginIsOpaque = false;
        }
        var previousSessionId = state.sessionId;
        state.windowSessionToken = incomingToken;
        state.sessionId = payload.sessionId || state.sessionId || (state.examId + '_' + Date.now());
        state.examId = payload.examId || state.examId;
        state.suiteSessionId = payload.suiteSessionId || state.suiteSessionId || null;
        state.startTime = toTimestampMs(payload.startTime, toTimestampMs(state.startTime, Date.now()));
        state.reviewMode = !!(payload.reviewMode || payload.readOnly);
        state.readOnly = !!(payload.readOnly || payload.reviewMode);
        state.initialized = true;
        diagnostics?.connect(state, payload);
        stopInitRequestLoop();
        if (state.reviewMode || state.readOnly) {
          clearAllPendingCompletionsForReview();
        }
        if (String(previousSessionId || '') !== String(state.sessionId || '')) {
          if (isCompletionSettled('default') && !state.suiteSessionId) {
            delete state.completedCompletions.default;
            clearTimeout(completionDebounceTimers.default);
            delete completionDebounceTimers.default;
            delete completionDebounceOptions.default;
            clearCompletionRetryTimers('default');
            syncLegacyCompletionState();
            if (practiceRestart?.previousSessionId === previousSessionId) finishPracticeRestart(true);
          }
          Object.keys(state.pendingCompletions).forEach(function (completionKey) {
            state.pendingCompletions[completionKey].payload = null;
          });
        }

        log('INIT_SESSION received — examId=' + state.examId + ' sessionId=' + state.sessionId + (state.reviewMode ? ' [reviewMode]' : ''));
        sendSessionReady('ready');
        if (!state.reviewMode && !state.readOnly) {
          Object.keys(state.pendingCompletions).forEach(function (completionKey) {
            sendPendingCompletion('init_received', completionKey);
          });
        }
      } else if (type === 'REPLAY_PRACTICE_RECORD') {
        var replayPayload = data.data || data;
        if (!isAuthenticatedHostEvent(event, data, replayPayload)) return;
        state.reviewMode = true;
        state.readOnly = true;
        clearAllPendingCompletionsForReview();
        var replaySig = [
          replayPayload.reviewSessionId || '',
          replayPayload.reviewAttemptId || '',
          replayPayload.recordId || '',
          Number.isInteger(replayPayload.reviewEntryIndex) ? replayPayload.reviewEntryIndex : 0,
          (replayPayload.entry && replayPayload.entry.examId) || state.examId || ''
        ].join('|');
        if (replaySig !== state.lastReplaySignature) {
          try {
            if (!applyListeningReplay(replayPayload)) return;
          } catch (error) {
            warn('Historical replay failed; retaining retry eligibility:', error);
            return;
          }
          state.lastReplaySignature = replaySig;
        }
        sendMessage('REPLAY_APPLIED', {
          examId: state.examId,
          sessionId: state.sessionId,
          reviewSessionId: replayPayload.reviewSessionId || null,
          reviewAttemptId: replayPayload.reviewAttemptId || null,
          recordId: replayPayload.recordId || null,
          reviewEntryIndex: Number.isInteger(replayPayload.reviewEntryIndex) ? replayPayload.reviewEntryIndex : 0
        });
      } else if (type === 'REVIEW_CONTEXT') {
        var reviewContext = data.data || data;
        if (!isAuthenticatedHostEvent(event, data, reviewContext)) return;
        applyListeningReviewContext(reviewContext);
      } else if (type === 'PRACTICE_SUBMIT_ACK' || type === 'PRACTICE_SUBMIT_FAILED') {
        var outcome = data.data || data;
        if (!isAuthenticatedHostEvent(event, data, outcome)) return;
        var pendingKey = Object.keys(state.pendingCompletions).find(function (completionKey) {
          return String(state.pendingCompletions[completionKey].submissionId || '') === String(outcome.submissionId || '');
        });
        var pending = pendingKey ? state.pendingCompletions[pendingKey] : null;
        if (!pending
          || String(outcome.sessionId || '') !== String(state.sessionId || '')) return;
        if (type === 'PRACTICE_SUBMIT_ACK') {
          diagnostics?.outcome(pending.submissionId, true);
          state.completedCompletions[pendingKey] = {
            submissionId: pending.submissionId,
            suiteId: pending.suiteId || null,
            completedAt: Date.now()
          };
          delete state.pendingCompletions[pendingKey];
          clearCompletionRetryTimers(pendingKey);
          syncLegacyCompletionState();
          log('PRACTICE_COMPLETE persisted, submissionId=' + outcome.submissionId);
          if (pendingKey === 'default') requestRestartAfterSave();
        } else {
          // Existing retries may already have committed; a rejection cannot
          // establish that every attempt failed to persist.
          diagnostics?.outcome(pending.submissionId, false, 'unconfirmed', outcome.errorCode);
          warn('PRACTICE_COMPLETE persistence failed, retrying submissionId=' + outcome.submissionId);
          scheduleCompletionRetries(pending.options || {});
        }
      }
    });
  }

  function extractExamIdFromUrl() {
    try {
      var url = window.location.href;
      var match = url.match(/[?&]examId=([^&]+)/);
      if (match) return decodeURIComponent(match[1]);
      var srcMatch = url.match(/[?&]src=([^&]+)/);
      if (srcMatch) {
        var src = decodeURIComponent(srcMatch[1]);
        var partMatch = src.match(/(P[1-4])/i);
        if (partMatch) return 'listening-' + partMatch[1].toLowerCase();
      }
      var pathParts = window.location.pathname.split('/');
      for (var i = pathParts.length - 1; i >= 0; i--) {
        var pm = pathParts[i].match(/(P[1-4])/i);
        if (pm) return 'listening-' + pm[1].toLowerCase();
      }
    } catch (e) {}
    return 'listening-unknown';
  }

  function bootstrap() {
    state.parentWindow = findParentWindow();
    if (!state.examId) {
      state.examId = extractExamIdFromUrl();
    }
    if (!state.sessionId) {
      state.sessionId = state.examId + '_' + Date.now();
    }
    state.startTime = Date.now();

    log('bootstrap — examId=' + state.examId);

    initMessageListener();

    hookAppFinish();
    startHookSync();
    hookButtonFinish();
    hookButtonReset();

    if (window.document.body) {
      hookMutationObserver();
    } else if (window.document.readyState !== 'loading') {
      hookMutationObserver();
    } else {
      window.document.addEventListener('DOMContentLoaded', hookMutationObserver);
    }

    sendSessionReady('bootstrapped');
    startInitRequestLoop();
    diagnostics?.ready(state.parentWindow);
  }

  window.__listeningBridgeComplete = onComplete;
  window.__listeningBridgeRestart = restartPractice;
  window.__listeningBridgeGetState = function () { return state; };

  function startBridge() {
    try { bootstrap(); }
    catch (error) { diagnostics?.failure('APP_BOOT_FAILED', 'initialize', 'not-committed', null, null, error); }
  }
  if (window.document.readyState === 'complete' || window.document.readyState === 'interactive') {
    startBridge();
  } else {
    window.document.addEventListener('DOMContentLoaded', startBridge);
  }
})();
