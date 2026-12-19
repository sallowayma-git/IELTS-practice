"""Stateful Tauri mock for the unified History page (all activities)."""
import json


WRITING_STATISTICS = {
    "count": 3,
    "latest": {
        "score": {"taskResponse": 7.0, "coherence": 6.5, "lexical": 7.5, "grammar": 6.5},
        "taskType": "task2",
        "submittedAt": "2026-08-10T08:30:00Z",
    },
    "average": {"taskResponse": 6.5, "coherence": 6.5, "lexical": 7.0, "grammar": 7.0},
}


def install_history_mock(page, items, statistics=None):
    """list/delete/clear/export honour the same contract the Rust commands do.

    window.__historyItems is the live table; window.__historyCalls records every
    invoke so tests can assert the exact command + arguments.  `statistics` is
    the history_writing_statistics payload (default: no writing statistics).
    """
    script = r"""
    (() => {
      window.__historyItems = __ITEMS__;
      window.__historyCalls = [];
      window.__historyStatistics = __STATISTICS__;
      const settings = new Map();
      const clearable = activity => window.__historyItems
        .filter(item => item.mode !== 'memorize' && (!activity || item.activity === activity))
        .map(item => item.id).sort();
      let confirmed = null;
      window.__TAURI__ = window.__TAURI__ || {};
      window.__TAURI_INTERNALS__ = window.__TAURI_INTERNALS__ || {};
      const filtered = (query = {}) => window.__historyItems.filter((item) => {
        if (item.mode === 'memorize') return false;
        const activeSuite = item.status === 'active' && item.mode === 'suite' && item.id === item.suiteId;
        if (!activeSuite && !['completed', 'failed', 'interrupted', 'cancelled'].includes(item.status)) return false;
        if (query.activity && item.activity !== query.activity) return false;
        if (query.taskType && item.taskType !== query.taskType) return false;
        const search = String(query.search || '').trim().toLowerCase();
        if (search && ![item.id, item.title, item.promptSnapshot, item.contentText].some(value => String(value || '').toLowerCase().includes(search))) return false;
        const date = String(item.submittedAt || item.startedAt).slice(0, 10);
        if (query.startDate && date < query.startDate) return false;
        if (query.endDate && date > query.endDate) return false;
        if ((query.minScore != null || query.maxScore != null) &&
          (item.scoreValue == null || (query.scoreScale && item.scoreScale !== query.scoreScale))) return false;
        if (query.minScore != null && item.scoreValue < query.minScore) return false;
        if (query.maxScore != null && item.scoreValue > query.maxScore) return false;
        return true;
      }).sort((a, b) => String(b.submittedAt || b.startedAt).localeCompare(String(a.submittedAt || a.startedAt)) || String(b.id).localeCompare(String(a.id)));
      const invoke = async (command, args = {}) => {
        window.__historyCalls.push({ command, args });
        if (command === 'history_question_statistics' && args.widget) {
          const { projection, filters } = args.widget;
          const rows = filtered(filters).filter(item => item.status === 'completed');
          const groups = Object.groupBy(rows, item => item.activity);
          if (projection === 'summary') {
            const data = Object.entries(groups).map(([activity, records]) => {
              const scored = records.filter(row => row.scoreValue != null);
              const covered = scored.filter(row => row.correctCount != null && row.questionCount > 0);
              return {
                activity, count: records.length, suites: records.filter(row => row.id === row.suiteId).length,
                sum: scored.reduce((sum, row) => sum + row.scoreValue, 0), scored: scored.length,
                marks: covered.reduce((sum, row) => sum + row.questionCount, 0),
                correct: covered.reduce((sum, row) => sum + row.correctCount, 0), covered: covered.length
              };
            });
            return { ok: true, data };
          }
          if (projection === 'scores') {
            const data = Object.values(groups).flatMap(records => {
              const scored = records.filter(row => row.scoreValue != null)
                .sort((a, b) => a.submittedAt.localeCompare(b.submittedAt) || a.id.localeCompare(b.id));
              return scored.slice(-30).map(row => ({
                activity: row.activity, value: row.scoreValue, at: row.submittedAt,
                suite: row.id === row.suiteId, total: scored.length
              }));
            });
            return { ok: true, data };
          }
        }
        if (command === 'list_history') {
          const query = args.query || {};
          const visible = filtered(query);
          const offset = Number(query.offset || 0);
          const limit = Math.max(1, Math.min(200, Number(query.limit ?? 20)));
          const nextCursor = offset + limit < visible.length ? String(offset + limit) : null;
          return { ok: true, data: {
            items: visible.slice(offset, offset + limit), total: visible.length, limit, offset, nextCursor,
            snapshotVersion: JSON.stringify(visible)
          } };
        }
        if (command === 'list_settings') return { ok: true, data: [...settings.values()] };
        if (command === 'upsert_setting') {
          const entry = args.cmd;
          settings.set(entry.key, entry);
          return { ok: true, data: entry };
        }
        if (command === 'jiufen_library') return [];
        if (command === 'checklist') {
          const today = '2026-08-11';
          if (args.action.kind !== 'range') return { ok: true, data: { today, tasks: [], lists: [] } };
          const sessions = window.__historyItems.map(record => ({ record, end: record.submittedAt, start: null }));
          return { ok: true, data: { ...args.action, tasks: [], sessions } };
        }
        if (command === 'get_history_detail' && args.attemptId === 'atlas-listening:archived') {
          return { ok: true, data: { attempt: { answers: [{ questionId: '1', answer: 'river' }], contentText: 'saved note' } } };
        }
        if (['online_suite_list', 'endless_list_active', 'reading_list_assets'].includes(command)) return { ok: true, data: [] };
        if (command === 'history_writing_statistics') {
          return { ok: true, data: window.__historyStatistics };
        }
        if (command === 'delete_history_attempts') {
          const ids = new Set(args.cmd?.attemptIds || []);
          const before = window.__historyItems.length;
          window.__historyItems = window.__historyItems.filter((item) => !ids.has(item.id));
          return { ok: true, data: before - window.__historyItems.length };
        }
        if (command === 'storage_usage_get') {
          const scopes = ['all', 'reading', 'writing', 'listening', 'vocabulary']
            .map(key => [key, clearable(key === 'all' ? null : key)]);
          return { ok: true, data: {
            history: Object.fromEntries(scopes.map(([key, ids]) => [key, ids.length])),
            historyVersions: Object.fromEntries(scopes.map(([key, ids]) => [key, JSON.stringify(ids)]))
          } };
        }
        if (command === 'history_issue_clear_token') {
          const activity = args.cmd?.activity || null;
          const ids = clearable(activity);
          if (args.expectedVersion !== JSON.stringify(ids)) return { ok: false, error: { code: 'history.scope_changed' } };
          confirmed = { activity, version: args.expectedVersion };
          return { ok: true, data: { token: 'mock-clear-token', expiresAt: '2026-10-11T12:30:00Z', clearableCount: ids.length } };
        }
        if (command === 'clear_history') {
          const scope = confirmed;
          confirmed = null;
          const activity = args.cmd?.activity || null;
          if (args.cmd?.token !== 'mock-clear-token' || scope?.activity !== activity) {
            return { ok: false, error: { code: 'history.clear_token', message: 'clear confirmation is missing', retryable: false } };
          }
          const ids = clearable(activity);
          if (scope.version !== JSON.stringify(ids)) return { ok: false, error: { code: 'history.scope_changed' } };
          const before = window.__historyItems.length;
          window.__historyItems = window.__historyItems.filter((item) => !ids.includes(item.id));
          return { ok: true, data: before - window.__historyItems.length };
        }
        if (command === 'export_history') {
          const { format, query } = args.cmd;
          const visible = filtered(query);
          const score = item => (item.scoreDisplay || '—') + (item.scoreEstimate ? ' (offline estimate)' : '');
          let body;
          if (format === 'json') body = JSON.stringify(visible);
          else if (format === 'markdown') body = ['# IELTS EVO History', ...visible.map(item => `- ${item.title} · ${score(item)}`)].join('\n');
          else {
            const cell = value => /[,"\r\n]/.test(value) ? `"${String(value).replace(/"/g, '""')}"` : value;
            const rows = visible.map(item => [item.id, item.activity, item.title, score(item)].map(cell).join(','));
            body = ['id,activity,title,score_display', ...rows].join('\n') + '\n';
          }
          return { ok: true, data: { format, body, recordCount: visible.length, total: visible.length, truncated: false } };
        }
        return { ok: true, data: null };
      };
      window.__TAURI__.core = { invoke };
      window.__TAURI_INTERNALS__.invoke = invoke;
    })();
    """.replace("__ITEMS__", json.dumps(items, ensure_ascii=False)).replace(
        "__STATISTICS__",
        json.dumps(statistics or {"count": 0}, ensure_ascii=False),
    )
    page.add_init_script(script)


def history_calls(page, command):
    return page.evaluate(
        "command => window.__historyCalls.filter((call) => call.command === command).map((call) => call.args)",
        command,
    )


def reading_item(index, title, score, **extra):
    return {
        "id": f"reading-{index}",
        "activity": "reading",
        "title": title,
        "status": "completed",
        "mode": "single",
        "submittedAt": f"2026-08-{10 - index:02d}T09:30:00.000Z",
        "durationMs": (index + 7) * 60_000,
        "scoreValue": score,
        "scoreScale": "ratio",
        "scoreLabel": "Accuracy",
        "scoreDisplay": f"{round(score * 100)}%",
        "taskType": "reading",
        "assetId": f"asset-{index}",
        "sessionId": f"session-{index}",
        **extra,
    }


def writing_item(index, title, band, task_type="task2", **extra):
    return {
        "id": f"writing-{index}",
        "activity": "writing",
        "title": title,
        "status": "completed",
        "mode": "single",
        "submittedAt": f"2026-08-{10 - index:02d}T08:30:00.000Z",
        "durationMs": 2_340_000,
        "scoreValue": band,
        "scoreScale": "band9",
        "scoreLabel": "Overall Band",
        "scoreDisplay": f"{band:.1f}",
        "taskType": task_type,
        **extra,
    }
