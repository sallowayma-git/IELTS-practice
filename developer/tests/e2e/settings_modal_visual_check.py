import json
import os
from pathlib import Path

from playwright.sync_api import expect, sync_playwright
from visual_test_support import assert_document_unlocked, assert_flat_surfaces


BASE_URL = os.environ.get("SETTINGS_VISUAL_BASE_URL", "http://127.0.0.1:4175")
REPORT_DIR = Path(__file__).parent / "reports"
CASES = (("desktop", 1440, 900), ("tablet", 1024, 768), ("mobile", 390, 844), ("small", 360, 800))


def install_tauri_mock(page):
    script = r"""
    (() => {
      window.__TAURI__ = window.__TAURI__ || {};
      window.__TAURI_INTERNALS__ = window.__TAURI_INTERNALS__ || {};
      window.__TAURI__.core = {
        invoke: async (command, args) => {
          if (command === 'lan_status' || command === 'lan_start' || command === 'lan_stop') {
            return {ok: true, data: {running: command === 'lan_start', pairingCode: '112233',
              addresses: [{ip: '192.168.1.10', url: 'http://192.168.1.10:1234'}]}};
          }
          if (command === 'device_sync') {
            window.syncCalls ??= [];
            window.syncCalls.push(args.action);
            if (args.action === 'status' && window.dropPoll) {
              window.dropPoll = false;
              return {ok:false,error:{code:'test.dropped_poll'}};
            }
            window.localName ??= "Nocturne";
            const labels = [window.longPeer || "Etude", "Prelude", "书房 🎹", "Trance", "Techno", "Symphony"];
            window.members ??= Array.from({length: 6}, (_, i) => ({
              id: String(i).repeat(64), target: i ? '192.168.1.' + (20 + i) : null, last: 1797264000000
            }));
            if (args.action === 'shuffle') window.localName = window.localName === 'Fugue' ? 'Synth' : 'Fugue';
            if (args.action === 'rename' && window.rejectSave) return {ok:true,data:{failed:true}};
            if (args.action === 'rename') window.localName = args.value;
            if (args.action === 'revoke') window.members = window.members.filter(m => m.id !== args.value);
            if (args.action === 'add') window.inviting = true;
            if (args.action === 'cancel') window.inviting = false;
            const detail = ['review','resolve','restore','text'].includes(args.action) ? JSON.parse(args.value) : {};
            if (args.action === 'restore') window.restoringVersion = detail.currentVersion;
            const rows = {
              requests: {kind:'request', key:'x:a:r', type:'removal', title:'Reading passage', revision:'r1'},
              copies: {kind:'copy', key:'v:task:c', type:'task', title:'Independent edits', restore:'live', revision:'r2',
                currentVersion:window.restoringVersion ? 'newer' : 'reviewed',
                comparison:{current:window.restoringVersion ? 'Vocabulary on Friday' : 'Vocabulary on Tuesday',earlier:'Reading on Monday'}},
              removed: {kind:'removed', key:'a:item', type:'practice', title:'Local record', revision:'-'}
            };
            const peers = Object.fromEntries(window.members.map((m, i) => [m.id, {
              phase:i===1?'offline':'done', changed:m.last, address:m.target, sent:4, received:2
            }]));
            const review = detail.section ? {items:[rows[detail.section]],more:false} : null;
            const result = {ok: true, data: {phase: window.inviting ? 'pair' : 'partial', paired: !window.inviting,
              names:{ local:window.localName, peers:Object.fromEntries(window.members.map(m => [m.id, labels[Number(m.id[0])]])) },
              stale:args.action === 'restore',localId:'7'.repeat(64), addresses:['192.168.1.10'], found:[], members: window.members, peers, review, options: {},
              counts: {requests:1,copies:1,removed:1,drafts:1}}};
            if (args.action === 'review' && window.holdReview) {
              await new Promise(resolve => { window.releaseReview = resolve });
            }
            return result;
          }
          if (command === 'storage_usage_get') {
            window.usage ??= {database: 104857600, wal: 10485760, attachments: 20971520, snapshots: 78643200,
              free: 41943040, operational: 1048576, attempts: 127, maintained: null, canCompact: true,
              syncBackups: {pairings:1, decisions:2, bytes:31457280},
              historyVersions: {writing:'shown'},
              history: {all: 125, reading: 60, writing: 35, listening: 30, vocabulary: 0}};
            return {ok: true, data: {...window.usage}};
          }
          if (command === 'history_issue_clear_token') {
            const key = args.cmd.activity || 'all';
            window.checkedVersion = args.expectedVersion;
            if (args.expectedVersion !== window.usage.historyVersions[key]) {
              return {ok:false, error:{code:'history.scope_changed'}};
            }
            return {ok:true, data:{token:'isolated', clearableCount:window.usage.history[key]}};
          }
          if (command === 'clear_history') window.unexpectedClear = true;
          if (command === 'storage_cleanup') {
            if (!args.confirmed) throw Error('unconfirmed cleanup');
            window.usage[args.scope] = 0;
            return {ok: true, data: true};
          }
          if (command === 'upsert_setting') {
            if (args.cmd.key === 'ui-appearance') window.appearance = args.cmd;
            return {ok:true, data:args.cmd};
          }
          if (command === 'list_settings') return {ok:true, data:window.appearance ? [window.appearance] : []};
          if (command === 'ai_list_configs') return { ok: true, data: [{
            id: 'cfg-visual-1', configName: 'Visual fixture', provider: 'openai',
            baseUrl: 'https://api.openai.com/v1', defaultModel: 'fixture-model',
            isEnabled: true, isDefault: true, hasSecret: true,
          }] };
          if (command === 'prompt_points_list') return { ok: true, data: [
            { pointId: 'writing.task1_scoring', group: 'writing', maxChars: 8000 },
            { pointId: 'writing.task2_scoring', group: 'writing', maxChars: 8000 },
            { pointId: 'coach.reading', group: 'coach', maxChars: 2000 },
            { pointId: 'agent.workspace', group: 'agent', maxChars: 2000 },
          ] };
          if (command === 'prompt_profiles_state') return { ok: true, data: { activeId: 'profile-1', profiles: [
            { id: 'profile-1', name: null, isActive: true, updatedAt: '2026-01-01T00:00:00Z', customizedPoints: ['writing.task2_scoring'] },
          ] } };
          if (command === 'prompt_profile_item_get') return { ok: true, data: { body: 'Visual fixture prompt.' } };
          if (['history_activity_days', 'endless_list_active', 'online_suite_list', 'practice_library_progress'].includes(command)) {
            return {ok: true, data: []};
          }
          if (['list_history', 'writing_topic_list'].includes(command)) {
            return {ok: true, data: {items:[], total:0, offset:0, limit:20, nextCursor:null}};
          }
          if (command === 'checklist') return {ok:true,data:{tasks:[],lists:[],sessions:[]}};
          if (command === 'reading_list_assets') return {ok: true, data:
            ['P1','P2','P3'].map((category,i) => ({id: 'p'+i, title: 'Passage '+i, category,
              activity:'reading', fingerprint:'fp'+i, schemaVersion:2, pdfOnly:true}))};
          if (command === 'writing_topic_statistics') return { ok: true, data: { total: 180,
            byTaskType:[{taskType:'task1',count:70},{taskType:'task2',count:110}] } };
          if (command === 'get_app_info') return { name: 'ielts-evo-tauri', version: '0.1.0', tauriVersion: '2', productName: 'IELTS EVO', host: 'tauri' };
          if (command === 'create_backup') return {ok:true, data:{path:'C:/test/export.json', manifest:{}}}
          if (command === 'pick_backup_import_path') return {ok:true, data:null}
          if (command === 'reading_export_archive') return {ok:true, data:{activity:'reading', count:0, submissions:[]}}
          if (command === 'reading_import_archive') {
            window.importedArchive = args.value
            return {ok:true,data:{committed:true,imported:1,failed:0}}
          }
          if (command === 'backup_status_get') return {ok:true, data:{integrity:'ok', readOnly:false, latestAuto:{createdAt:'2026-01-02T09:30:00Z'}}}
          if (command === 'create_restore_point') {
            window.savedPoint = {name:'pre-manual-2.db', source:'manual', grantId:'manual', createdAt:'2026-01-03T09:30:00Z', sizeBytes:1024}
            return {ok:true, data:null}
          }
          if (command === 'list_backups') return { ok: true, data: [
            ...(window.savedPoint ? [window.savedPoint] : []),
            { name: 'pre-daily-1.db', source: 'daily', grantId: 'grant-2', createdAt: '2026-01-02T09:30:00Z', sizeBytes: 2048 },
            { name: 'ielts-evo-backup-1.json', source: 'export', grantId: 'grant-1', displayPath: 'C:/atlas/backups/ielts-evo-backup-1.json', createdAt: '2026-01-01T09:30:00Z', modifiedAt: '2026-01-01T09:30:00Z', sizeBytes: 2048 },
          ] };
          if (command === 'ota_check') return { configured: false, currentVersion: '0.1.0', app: null, notes: null, downloadPages: [], content: [], source: null, message: '此构建未配置签名更新通道。' };
          return { ok: true, data: null };
        }
      };
    })();
    """
    page.add_init_script(script)


def capture_settings_dialog(page, path):
    # Wait for the entrance animation to finish before capturing the compositor frame.
    dialog = page.locator(".settings-detail-modal > .settings-detail-panel:visible").last
    dialog.evaluate("el => Promise.all(el.getAnimations().map(a => a.finished))")
    assert dialog.evaluate("el => getComputedStyle(el).opacity === '1'"), path.name
    page.screenshot(path=str(path), animations="disabled")


def check_devices(page, name):
    rail = page.locator(".settings-rail").inner_text()
    assert "平板访问" not in rail and "多设备" not in rail
    general = page.locator("#settings-general")
    selectors = ["[data-jiufen-account]", "[data-idictation-account]", "#settings-lan", "#settings-sync", "#show-onboarding-btn"]
    tops = [general.locator(s).bounding_box()["y"] for s in selectors]
    assert tops == sorted(tops)
    general.screenshot(path=str(REPORT_DIR / f"settings-general-{name}.png"))
    switch = general.locator("#lan-switch")
    assert not general.locator("#sync-details").is_visible()
    general.locator(".sync-toggle").click()
    general.locator("#sync-details").wait_for()
    general.locator(".sync-toggle").click()
    switch.click()
    general.locator("#sync-details").wait_for()
    assert "112233" in general.inner_text()
    assert "用平板相机扫描二维码" not in general.inner_text()  # No QR image in this fixture.
    assert set(page.evaluate("syncCalls")) == {"status"}
    switch.click()
    general.locator("#sync-details").wait_for(state="hidden")
    trigger = general.locator("[data-settings-open=devices]")
    trigger.click()
    dialog = page.locator(".device-sync-dialog")
    members = dialog.locator(".sync-members")
    members.wait_for()
    assert members.evaluate("el => el.scrollHeight > el.clientHeight && el.scrollWidth <= el.clientWidth + 1")
    assert members.locator("li").count() == 6
    assert 'Nocturne' in dialog.locator('[data-sync-local]').inner_text()
    assert '192.168.1.10' in dialog.locator('[data-sync-local]').inner_text()
    assert "Prelude" in members.inner_text() and "192.168.1.21" in members.inner_text()
    capture_settings_dialog(page, REPORT_DIR / f"settings-devices-{name}.png")
    local = dialog.locator('[data-sync-local]')
    local.locator('[data-name-shuffle]').click()
    local.get_by_text('Fugue', exact=True).wait_for()
    edit = local.locator('[data-name-edit]')
    edit.click()
    field = local.get_by_role('textbox', name='本机名称')
    assert field.evaluate("el => el === document.activeElement") and field.input_value() == 'Fugue'
    for invalid in ['   ', 'x' * 33, '\u202eabc', '\u00ad', '\u2800']:
        field.fill(invalid)
        assert local.locator('button[type=submit]').is_disabled()
    field.press('Escape')
    assert edit.evaluate("el => el === document.activeElement")
    assert 'rename' not in page.evaluate('syncCalls')
    edit.click()
    field.fill('  书桌 · 练习本 🎶  ')
    if name == 'desktop':
        page.evaluate("window.dropPoll = true")
        page.wait_for_function("window.dropPoll === false")
        members.wait_for(state='hidden')
        assert field.input_value().strip() == '书桌 · 练习本 🎶'
        members.wait_for()
        assert field.input_value().strip() == '书桌 · 练习本 🎶'
    capture_settings_dialog(page, REPORT_DIR / f"settings-name-{name}.png")
    actions = local.locator('form button')
    assert abs(actions.first.bounding_box()['y'] - actions.last.bounding_box()['y']) < 2
    assert dialog.evaluate("el => el.scrollWidth <= el.clientWidth + 1")
    page.evaluate("window.rejectSave = true")
    field.press('Enter')
    local.get_by_role('alert').wait_for()
    assert field.input_value().strip() == '书桌 · 练习本 🎶'
    page.evaluate("window.rejectSave = false")
    field.press('Enter')
    local.get_by_text('书桌 · 练习本 🎶', exact=True).wait_for()
    assert page.evaluate("window.localName") == '书桌 · 练习本 🎶'
    assert '777777' in local.inner_text() and '192.168.1.10' in local.inner_text()
    assert members.locator('bdi').all_text_contents() == ['Etude', 'Prelude', '书房 🎹', 'Trance', 'Techno', 'Symphony']
    page.evaluate("window.holdReview = true")
    dialog.locator("[data-review-section=requests]").click()
    page.wait_for_function("typeof window.releaseReview === 'function'")
    local.locator('[data-name-shuffle]').click()
    local.get_by_text('Fugue', exact=True).wait_for()
    page.evaluate("window.holdReview = false; window.releaseReview()")
    dialog.locator('[data-sync-review]').wait_for()
    assert local.locator('[data-device-name]').inner_text() == 'Fugue'
    dialog.locator('[data-sync-review] .sync-heading button').click()
    for section, title in [('requests', 'Reading passage'), ('copies', 'Independent edits'), ('removed', 'Local record')]:
        dialog.locator(f"[data-review-section={section}]").click()
        review = dialog.locator("[data-sync-review]")
        review.get_by_text(title, exact=False).first.wait_for()
        assert review.locator(".sync-item").count() == 1
        if section == 'copies':
            assert "Vocabulary on Tuesday" in review.inner_text() and "Reading on Monday" in review.inner_text()
            review.locator(".sync-item button").first.click()
            page.locator(".dialog-overlay .btn-secondary").click()
            assert "restore" not in page.evaluate("syncCalls")
    members.locator("button").last.click()
    assert 'Symphony' in page.locator(".dialog-overlay").inner_text()
    page.locator(".dialog-overlay .btn-danger").click()
    page.wait_for_function("document.querySelectorAll('.sync-members li').length === 5")
    assert "Symphony" not in members.inner_text() and "192.168.1.25" not in members.inner_text()
    dialog.get_by_role("button", name="添加设备").click()
    dialog.locator("[data-cancel-pairing]").wait_for()
    assert not dialog.get_by_role("button", name="解除全部配对").count()
    dialog.locator("[data-cancel-pairing]").click()
    members.wait_for()
    assert members.locator("li").count() == 5 and "stop" not in page.evaluate("syncCalls")
    page.keyboard.press("Escape")
    dialog.wait_for(state="detached")
    assert trigger.evaluate("node => node === document.activeElement")
    assert_document_unlocked(page, name)


def check_storage(page, name):
    tabs = page.locator(".library-data-dialog .settings-tabs")
    assert tabs.evaluate("el => el.scrollWidth <= el.clientWidth + 1")
    assert tabs.locator("button").count() == 4
    overview = page.locator(".library-data-dialog")
    overview.locator(".storage-chart").wait_for()
    assert "205.0 MiB" in overview.inner_text()
    assert overview.locator("[data-section=reading] .data-value").inner_text() == "3"
    assert overview.locator("[data-section=writing] .data-value").inner_text() == "180"
    assert overview.locator("[data-section=history] .data-value").inner_text() == "125"
    assert overview.evaluate("el => el.scrollWidth <= el.clientWidth + 1")
    capture_settings_dialog(page, REPORT_DIR / f"settings-overview-{name}.png")
    panel = page.locator("[data-storage-usage]")
    panel.locator(".storage-chart").wait_for()
    assert "205.0 MiB" in panel.inner_text()
    assert "30.0 MiB" in panel.inner_text()
    assert panel.evaluate("el => el.scrollWidth <= el.clientWidth + 1")
    capture_settings_dialog(page, REPORT_DIR / f"settings-storage-{name}.png")
    action = panel.locator("[data-storage-key=wal] button")
    action.click()
    page.locator(".dialog-overlay .btn-secondary").click()
    assert page.evaluate("usage.wal") == 10485760
    action.click()
    page.locator(".dialog-overlay .btn-primary").click()
    page.wait_for_function("document.querySelector('[data-storage-key=wal] button').disabled")
    assert "195.0 MiB" in panel.inner_text()
    assert "195.0 MiB" in overview.inner_text()
    overview.locator("[data-section=reading]").click()
    assert page.locator(".library-data-dialog [data-part]").count() == 3
    page.locator(".library-data-dialog [data-section=writing]").click()
    page.locator("#load-library-btn").wait_for()


def read_geometry(page):
    return page.evaluate(
        """
        () => {
          const overlay = document.querySelector('.settings-page > .dialog-overlay');
          const dialog = overlay?.querySelector(':scope > .dialog');
          const detail = document.querySelector('.settings-detail-modal');
          const shell = document.querySelector('.atlas-source-ui');
          const overlayRect = overlay?.getBoundingClientRect();
          const dialogRect = dialog?.getBoundingClientRect();
          return {
            viewport: [innerWidth, innerHeight],
            overlayPosition: overlay ? getComputedStyle(overlay).position : '',
            overlayZIndex: overlay ? getComputedStyle(overlay).zIndex : '',
            overlayDisplay: overlay ? getComputedStyle(overlay).display : '',
            dialogMaxHeight: dialog ? getComputedStyle(dialog).maxHeight : '',
            dialogOverflow: dialog ? getComputedStyle(dialog).overflowY : '',
            dialogWithinViewport: Boolean(dialogRect && dialogRect.top >= 0 && dialogRect.bottom <= innerHeight + 1),
            overlayCoversViewport: Boolean(overlayRect && overlayRect.width >= innerWidth && overlayRect.height >= innerHeight),
            overlayAboveNav: Boolean(overlay?.contains(document.elementFromPoint(innerWidth / 2, 8))),
            documentLocked: [document.documentElement, document.body].every(node => getComputedStyle(node).overflowY === 'hidden'),
            detailZIndex: detail ? getComputedStyle(detail).zIndex : '',
            shellOverflow: shell ? getComputedStyle(shell).overflow : ''
          };
        }
        """
    )


def read_detail_surface_geometry(page):
    return page.evaluate(
        """
        () => {
          const panel = document.querySelector('.settings-detail-panel');
          const sections = [...document.querySelectorAll('.settings-detail-panel > .settings-panel')];
          const nested = [...document.querySelectorAll('.settings-detail-panel > .settings-panel :is(.settings-list__row, .mode-card, .custom-temperature-panel)')];
          return {
            panelOutline: panel ? parseFloat(getComputedStyle(panel).borderTopWidth) : 0,
            sectionCount: sections.length,
            sectionShadows: sections.map((section) => getComputedStyle(section).boxShadow),
            nestedShadows: nested.map((section) => getComputedStyle(section).boxShadow),
            detailOverflow: panel ? getComputedStyle(panel).overflowY : '',
            tabs: [...document.querySelectorAll('.settings-detail-panel .settings-tabs .settings-tab')].map(node => node.textContent.trim()),
            modes: [...document.querySelectorAll('.settings-detail-panel .mode-card')].map(node => ({
              active: node.classList.contains('active'),
              background: getComputedStyle(node).backgroundColor,
            }))
          };
        }
        """
    )


def read_about_geometry(page):
    return page.evaluate(
        """
        () => {
          const about = document.querySelector('#settings-info');
          const modal = document.querySelector('.settings-detail-modal');
          const signature = about?.querySelector('a.about-signature');
          return {
            present: Boolean(about && about.offsetParent !== null),
            infoRows: about ? about.querySelectorAll('.about-info .info-row').length : 0,
            featureRows: about ? about.querySelectorAll('.about-features li').length : 0,
            productName: about?.querySelector('.about-identity__name')?.textContent.trim() || '',
            version: about?.querySelector('.version')?.textContent.trim() || '',
            updateControls: Boolean(about?.querySelector('#check-updates-btn') && about.querySelector('#ota-auto-check')),
            signature: Boolean(signature?.querySelector('img[alt="Salloway"]')?.naturalWidth && signature.querySelector('.about-signature__horse')?.naturalWidth),
            profile: signature?.href || '',
            github: about?.querySelector('.about-github')?.href || '',
            insideModal: Boolean(about && modal && modal.contains(about)),
            aboutTrigger: document.querySelectorAll('[data-settings-open="about"]').length,
          };
        }
        """
    )


def assert_about_inline(name, geometry):
    if not geometry['present']:
        raise AssertionError(f'{name}: about section is not rendered on the page')
    if geometry['insideModal']:
        raise AssertionError(f'{name}: about content still lives inside the settings dialog')
    if geometry['aboutTrigger']:
        raise AssertionError(f'{name}: about still exposes a dialog trigger')
    if geometry['infoRows'] or geometry['featureRows']:
        raise AssertionError(f'{name}: about still lists runtime or feature details: {geometry}')
    if geometry['productName'] != 'IELTS EVO' or not geometry['version']:
        raise AssertionError(f'{name}: inline about lost its identity block: {geometry}')
    if not geometry['updateControls'] or not geometry['signature']:
        raise AssertionError(f'{name}: about is missing its update controls or signature: {geometry}')
    if geometry['profile'] != 'https://github.com/sallowayma-git':
        raise AssertionError(f'{name}: the signature points to the wrong profile: {geometry}')
    if geometry['github'] != 'https://github.com/sallowayma-git/IELTS-practice':
        raise AssertionError(f'{name}: about points to the wrong repository: {geometry}')


def assert_detail_surfaces(name, geometry):
    if geometry["sectionCount"] == 0:
        raise AssertionError(f"{name}: detail tab has no content section")
    if geometry["panelOutline"] < 1:
        raise AssertionError(f"{name}: detail panel lost its outlined layer")
    modes = geometry['modes']
    if modes and (sum(mode['active'] for mode in modes) != 1 or len({mode['background'] for mode in modes}) < 2):
        raise AssertionError(f"{name}: selected temperature mode is not visually distinct: {modes}")


def assert_geometry(name, geometry):
    if geometry["overlayPosition"] != "fixed":
        raise AssertionError(f"{name}: settings overlay is not fixed")
    if int(geometry["overlayZIndex"]) <= int(geometry["detailZIndex"] or '0') or not geometry['overlayAboveNav']:
        raise AssertionError(f"{name}: secondary overlay is obscured by the settings detail or navigation")
    if geometry["overlayDisplay"] not in ("grid", "flex"):
        raise AssertionError(f"{name}: settings overlay has no centered layout")
    if geometry["dialogMaxHeight"] in ("", "none", "auto"):
        raise AssertionError(f"{name}: dialog has no bounded max-height")
    if geometry["dialogOverflow"] not in ("auto", "scroll"):
        raise AssertionError(f"{name}: dialog is not internally scrollable")
    if not geometry["overlayCoversViewport"]:
        raise AssertionError(f"{name}: overlay does not cover the viewport")
    if not geometry["dialogWithinViewport"]:
        raise AssertionError(f"{name}: dialog escapes the viewport")
    if geometry["shellOverflow"] != "hidden" or not geometry['documentLocked']:
        raise AssertionError(f"{name}: app shell remains scrollable while dialog is open")


def assert_dialog_above_rail(page, name):
    """The sticky settings rail must not paint over an open dialog, and focus must have moved into it."""
    probe = page.evaluate(
        """
        () => {
          const rail = document.querySelector('.settings-rail')?.getBoundingClientRect();
          const modal = document.querySelector('.settings-detail-modal');
          if (!rail || !modal) return { skipped: true };
          const x = rail.left + rail.width / 2;
          const y = rail.top + rail.height / 2;
          const inViewport = x >= 0 && y >= 0 && x < innerWidth && y < innerHeight;
          const hit = inViewport ? document.elementFromPoint(x, y) : null;
          return { inViewport, covered: Boolean(hit?.closest('.settings-detail-modal')), focusInside: modal.contains(document.activeElement) };
        }
        """
    )
    if probe.get("inViewport") and not probe["covered"]:
        raise AssertionError(f"{name}: settings rail is painted above the open dialog: {probe}")
    if not probe.get("skipped") and not probe["focusInside"]:
        raise AssertionError(f"{name}: focus did not move into the open dialog: {probe}")


def open_prompt_manager(page, name):
    page.locator('[data-settings-open="prompts"]').click()
    page.wait_for_selector(".prompt-manager-dialog")
    page.wait_for_selector(".prompt-manager-dialog [data-prompt-point]")
    geometry = page.evaluate(
        """
        () => ({
          groups: document.querySelectorAll('.prompt-manager-dialog [data-prompt-group]').length,
          rules: document.querySelectorAll('.prompt-manager-dialog .prompt-groups__rule').length,
          pills: [...document.querySelectorAll('.prompt-manager-dialog [data-prompt-point]')].map(node => node.textContent.trim()),
          customized: document.querySelectorAll('.prompt-manager-dialog .prompt-pill.is-customized').length,
          snapshot: document.querySelector('.prompt-manager-dialog select')?.selectedOptions[0]?.textContent.trim() || '',
        })
        """
    )
    if geometry["groups"] < 2 or geometry["rules"] != geometry["groups"] - 1:
        raise AssertionError(f"{name}: prompt groups are not divided by rules: {geometry}")
    if geometry["customized"] != 1 or geometry["snapshot"] != "未命名快照":
        raise AssertionError(f"{name}: prompt snapshot state is wrong: {geometry}")
    page.locator('.prompt-manager-dialog [data-prompt-point="writing.task1_scoring"]').click()
    page.wait_for_selector(".prompt-editor-dialog textarea")
    page.get_by_role("button", name="关闭小作文评分").click()
    page.wait_for_selector(".prompt-editor-dialog", state="detached")
    page.get_by_role("button", name="关闭自定义提示词").click()
    page.wait_for_selector(".prompt-manager-dialog", state="detached")
    return geometry


def check_data_card(page, name):
    card = page.locator('#settings-data')
    card.scroll_into_view_if_needed()
    assert card.locator('[data-transfer]').count() == 2
    assert not card.locator('.storage-chart, .settings-path, .settings-stats').count()
    assert card.evaluate("el => el.scrollWidth <= el.clientWidth + 1")
    assert 'settings.' not in card.inner_text()
    if name.startswith("en-"):
        assert not card.evaluate(r"el => /[\u4e00-\u9fff]/.test(el.innerText)")
    page.mouse.move(1, 1)
    card.screenshot(animations='disabled', path=REPORT_DIR / f"data-card-{name}.png")
    for mode in ['import', 'export']:
        card.locator(f'[data-transfer={mode}]').click()
        dialog = page.locator('.transfer-dialog')
        dialog.locator(f'[data-action={mode}-reading-archive]').wait_for()
        assert dialog.locator('#restore-backup-btn' if mode == 'import' else '#create-backup-btn').is_visible()
        assert dialog.evaluate("el => el.scrollWidth <= el.clientWidth + 1")
        assert 'settings.' not in dialog.inner_text()
        capture_settings_dialog(page, REPORT_DIR / f"data-{mode}-{name}.png")
        if mode == 'import':
            dialog.locator('#restore-backup-btn').click()
            dialog.locator('.inline-message-info').wait_for()
            dialog.locator('[data-reading-archive-import-input]').set_input_files({
                'name': 'archive-export.json', 'mimeType':'application/json', 'buffer':b'{"activity":"reading"}'
            })
            dialog.locator('.inline-message-success').wait_for()
            assert page.evaluate('window.importedArchive.activity') == 'reading'
        else:
            dialog.locator('#create-backup-btn').click()
            dialog.get_by_text('C:/test/export.json', exact=False).wait_for()
            with page.expect_download() as download:
                dialog.locator('[data-action=export-reading-archive]').click()
            assert 'reading-practice-export' in download.value.suggested_filename
        page.keyboard.press('Escape')
        dialog.wait_for(state='detached')
        assert 'export.json' not in card.inner_text()
    auto = card.locator('[data-auto-save]').inner_text()
    card.locator('[data-save-point]').click()
    card.locator('[role=status]').wait_for()
    assert card.locator('[data-auto-save]').inner_text() == auto


def open_time_machine(page, name):
    check_data_card(page, name)
    page.locator('[data-settings-open="time-machine"]').click()
    page.wait_for_selector(".time-machine-dialog .settings-list__row")
    row = page.locator(".time-machine-dialog .settings-list__row")
    if row.get_by_text("手动导出", exact=True).count() != 1:
        raise AssertionError(f"{name}: a manual IELTS EVO export has the wrong restore-point label")
    assert row.get_by_text("手动保存", exact=True).count() == 1
    capture_settings_dialog(page, REPORT_DIR / f"data-time-{name}.png")
    geometry = {"points": row.count(), "automatic": row.get_by_text("自动保存", exact=True).count()}
    restorable = row.get_by_role("button", name="恢复到此时间点").count()
    if geometry["automatic"] < 1 or restorable != geometry["points"]:
        raise AssertionError(f"{name}: an automatic save is missing or cannot be restored: {geometry}")
    page.get_by_role("button", name="关闭时光机").click()
    page.wait_for_selector(".time-machine-dialog", state="detached")
    return geometry


def check_english_layers(browser, name, width, height):
    page = browser.new_page(viewport={"width": width, "height": height})
    page.set_default_timeout(6500)
    install_tauri_mock(page)
    page.goto(f"{BASE_URL}/#/settings", wait_until="networkidle")
    page.locator('[data-appearance-locale="en-US"]').click()
    page.locator('[data-appearance-locale="en-US"][aria-pressed=true]').wait_for()
    if name in ("tablet", "small"):
        page.locator('[data-appearance-theme="dark"]').click()
        page.locator('[data-appearance-theme="dark"][aria-pressed=true]').wait_for()
    check_data_card(page, 'en-' + name)
    page.locator('#settings-reading button').click()
    dialog = page.locator(".library-data-dialog")
    assert dialog.locator("h3").first.inner_text() == "Data management"
    tabs = dialog.locator('.settings-tabs')
    assert tabs.locator("button").count() == 4
    assert tabs.evaluate("el => el.scrollWidth <= el.clientWidth + 1")
    for key in ["storage", "reading", "writing", "history"]:
        tabs.locator(f"[data-section={key}]").click()
        layer = dialog.locator(".settings-panel:visible")
        layer.wait_for()
        assert dialog.evaluate("el => el.scrollWidth <= el.clientWidth + 1")
        assert layer.evaluate("el => el.scrollWidth <= el.clientWidth + 1"), (key, name)
        assert not layer.evaluate(r"el => /[\u4e00-\u9fff]|(?:settings|storage)\.[a-z]/.test(el.innerText)"), layer.inner_text()
        if key == "storage":
            assert "205.0 MiB" in layer.inner_text()
        if key == "reading":
            assert layer.locator('[data-part=P1] .stat-value').inner_text() == '1'
        if key == "writing":
            assert layer.locator('[data-task="2"] .stat-value').inner_text() == '110'
        capture_settings_dialog(page, REPORT_DIR / f"settings-{key}-en-{name}.png")
    dialog.locator('[data-history=writing] .btn-danger-ghost').click()
    assert '35 eligible' in page.locator('.dialog-overlay').inner_text()
    # A new record arrived after the learner had already read the count.
    page.evaluate("window.usage.history = {...window.usage.history, writing:36, all:126}")
    keyword = page.locator('.dialog-overlay input')
    keyword.fill(keyword.get_attribute('placeholder'))
    page.locator('.dialog-overlay .btn-danger').click()
    page.wait_for_function("document.querySelector('[data-history=writing]').innerText.includes('36 eligible')")
    overlay = page.locator('.dialog-overlay')
    assert 'changed' in overlay.inner_text().lower(), overlay.inner_text()
    assert not page.evaluate('window.unexpectedClear')
    page.locator('.dialog-overlay .btn-secondary').click()
    # The second change replaces one record with another. Count stays at 36.
    dialog.locator('[data-history=writing] .btn-danger-ghost').click()
    assert '36 eligible' in overlay.inner_text()
    page.evaluate("window.usage.historyVersions = {writing:'replaced'}")
    keyword.fill(keyword.get_attribute('placeholder'))
    overlay.locator('.btn-danger').click()
    overlay.get_by_text('The selected records changed.', exact=False).wait_for()
    assert page.evaluate('window.checkedVersion') == 'shown'
    assert not page.evaluate('window.unexpectedClear')
    overlay.locator('.btn-secondary').click()
    dialog.locator('.settings-detail-close').click()
    page.locator('[data-settings-open=devices]').click()
    devices = page.locator('.device-sync-dialog')
    assert "Some devices are offline" in devices.inner_text()
    capture_settings_dialog(page, REPORT_DIR / f"settings-devices-en-{name}.png")
    devices.get_by_role('button', name='Rename', exact=True).click()
    field = devices.get_by_role('textbox', name='Device name')
    field.fill('W' * 32)
    actions = devices.locator('[data-sync-local] form button')
    assert abs(actions.first.bounding_box()['y'] - actions.last.bounding_box()['y']) < 2
    capture_settings_dialog(page, REPORT_DIR / f"settings-name-en-{name}.png")
    devices.get_by_role('button', name='Save', exact=True).click()
    devices.get_by_text('W' * 32, exact=True).wait_for()
    assert devices.evaluate("el => el.scrollWidth <= el.clientWidth + 1")
    devices.get_by_role('button', name='Shuffle', exact=True).click()
    devices.get_by_text('Fugue', exact=True).wait_for()
    page.evaluate("window.longPeer = 'W'.repeat(32)")
    devices.locator('.sync-members').get_by_text('W' * 32, exact=True).wait_for()
    devices.locator('.sync-members li button').first.click()
    assert 'W' * 32 in overlay.inner_text() and '000000' in overlay.inner_text()
    assert overlay.locator('.dialog-sm').evaluate("el => el.scrollWidth <= el.clientWidth + 1")
    overlay.locator('.btn-secondary').click()
    for note in ("Deletion requests (1)", "Earlier versions (1)", "Drafts with updates (1)", "Deleted only here (1)"):
        assert note in devices.inner_text(), note
    devices.locator('summary').click()
    assert "VPN" in devices.inner_text()
    devices.locator('[data-review-section=copies]').click()
    devices.locator('.sync-comparison').wait_for()
    assert "Earlier text" in devices.inner_text()
    assert devices.evaluate("el => el.scrollWidth <= el.clientWidth + 1")
    capture_settings_dialog(page, REPORT_DIR / f"settings-sync-en-{name}.png")
    devices.locator('.sync-item button').first.click()
    overlay.locator('.btn-danger').click()
    overlay.get_by_text('This item has changed.', exact=False).wait_for()
    assert page.evaluate('window.restoringVersion') == 'reviewed'
    overlay.locator('.btn-secondary').click()
    assert 'Vocabulary on Friday' in devices.inner_text()
    page.close()


def check_layer_destinations(browser):
    page = browser.new_page(viewport={"width": 1024, "height": 768})
    page.set_default_timeout(7500)
    install_tauri_mock(page)
    for name, selector, query, destination in [
        ("reading", "[data-part=P2]", "part=P2", "[data-library-part=P2][aria-pressed=true]"),
        ("writing", "[data-task='2']", "type=task2", "#topic-filter-type [aria-pressed=true]"),
        ("history", "[data-history=writing] .btn-secondary", "activity=writing", "[data-history-tab=writing][aria-selected=true]"),
    ]:
        page.goto(f"{BASE_URL}/#/settings", wait_until="networkidle")
        page.locator('#settings-reading button').click()
        page.locator(f'[data-section={name}]').click()
        page.locator('.library-data-dialog').locator(selector).click()
        page.locator('.library-data-dialog').wait_for(state='detached')
        if name != 'history':
            # 1024x768 is compact: the applied filter is counted on the 筛选 button and shown inside it.
            toggle = page.locator('[data-library-filter-toggle]')
            expect(toggle).to_have_text('筛选 · 1')
            toggle.click()
        active = page.locator(destination)
        active.wait_for()
        assert query in page.url, page.url
        if name == 'writing':
            assert active.inner_text() == 'Task 2', active.inner_text()
        assert_document_unlocked(page, name)
    page.evaluate("""() => {
      const core = window.__TAURI__.core, invoke = core.invoke
      core.invoke = async (cmd, args) => cmd === 'backup_status_get'
        ? {ok:true, data:{readOnly:true, integrity:'corrupt', integrityDetail:'Read-only fixture'}}
        : invoke(cmd, args)
    }""")
    page.goto(f"{BASE_URL}/#/settings")
    page.get_by_text("Read-only fixture").first.wait_for()
    page.locator('#settings-reading button').click()
    panel = page.locator('.library-data-dialog')
    panel.locator('.storage-chart').wait_for()
    panel.locator('[data-section=storage]').click()
    assert panel.locator('[data-storage-key] button:disabled, button[data-storage-key]:disabled').count() == 5
    panel.locator('[data-section=history]').click()
    assert panel.locator('[data-history] .btn-danger-ghost:disabled').count() == 5
    panel.locator('[data-section=reading]').click()
    assert not panel.locator('[data-action=import-reading-archive]').count()
    panel.locator('.settings-detail-close').click()
    assert page.locator('[data-save-point]').is_disabled()
    page.locator('[data-transfer=import]').click()
    assert page.locator('[data-action=import-reading-archive]').is_disabled()
    page.close()


def main():
    REPORT_DIR.mkdir(parents=True, exist_ok=True)
    report = []
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(headless=True)
        try:
            check_layer_destinations(browser)
            for name, width, height in CASES:
                page = browser.new_page(viewport={"width": width, "height": height})
                install_tauri_mock(page)
                page.goto(f"{BASE_URL}/#/settings", wait_until="networkidle")
                page.wait_for_selector(".settings-page #show-onboarding-btn")
                check_devices(page, name)
                about = read_about_geometry(page)
                assert_about_inline(name, about)
                coach = page.locator("#coach-name-input")
                assert coach.evaluate("""input => {
                    const a = input.getBoundingClientRect()
                    const b = input.nextElementSibling.getBoundingClientRect()
                    return a.width > 0 && a.right <= b.left && Math.abs(a.y + a.height / 2 - b.y - b.height / 2) < 2
                }"""), f"{name}: coach name and save action must share one row"

                page.locator("#show-onboarding-btn").click()
                page.wait_for_selector("[data-tour-card][role=dialog]")
                onboarding = page.evaluate(
                    """
                    () => {
                      const card = document.querySelector('[data-tour-card]').getBoundingClientRect();
                      return { inViewport: card.left >= 0 && card.top >= 0 && card.right <= innerWidth && card.bottom <= innerHeight,
                               progress: document.querySelector('[data-tour-progress]')?.textContent.trim() };
                    }
                    """
                )
                if not onboarding["inViewport"] or onboarding["progress"] is not None:
                    raise AssertionError(f"{name}: guided tour welcome card is wrong: {onboarding}")
                expect(page.locator("[data-tour-next]")).to_have_text("开始引导")
                expect(page.locator("[data-tour-skip]")).to_have_text("暂时跳过")
                page.locator("[data-tour-next]").click()
                expect(page.locator("[data-tour-progress]")).to_have_text("1 / 8")
                page.locator("[data-tour-skip-chapter]").click()
                expect(page.locator("[data-tour-progress]")).to_have_text("2 / 8")
                page.keyboard.press("Escape")
                page.wait_for_selector("[data-guided-tour]", state="detached")
                assert_document_unlocked(page, name)
                # The tour walked away from 设置; come back for the dialogs below.
                page.goto(f"{BASE_URL}/#/settings", wait_until="networkidle")
                page.wait_for_selector(".settings-page #show-onboarding-btn")

                page.locator("#check-updates-btn").click()
                page.wait_for_selector(".settings-page > .dialog-overlay")
                update = read_geometry(page)
                assert_geometry(f"{name}: update", update)
                page.locator(".settings-page > .dialog-overlay .btn-warm-sand").click()

                page.locator('[data-settings-open="api"]').click()
                page.wait_for_selector(".settings-detail-modal")
                assert_dialog_above_rail(page, name)
                detail_surfaces = {}
                for tab_name in ("模型参数", "API 配置"):
                    page.locator(".settings-detail-modal .settings-tab").filter(has_text=tab_name).click()
                    page.wait_for_timeout(30)
                    if tab_name == '模型参数':
                        page.locator('.settings-detail-modal .mode-card').filter(has_text='自定义模式').click()
                        page.wait_for_selector('.custom-temperature-panel')
                    if tab_name == 'API 配置':
                        page.wait_for_selector('.settings-detail-panel .settings-list__row')
                    detail_surfaces[tab_name] = read_detail_surface_geometry(page)
                    assert_detail_surfaces(f"{name}: {tab_name}", detail_surfaces[tab_name])
                    expected_tabs = ["API 配置", "模型参数"]
                    if detail_surfaces[tab_name]['tabs'] != expected_tabs:
                        raise AssertionError(f"{name}: settings dialog tabs changed: {detail_surfaces[tab_name]['tabs']}")
                    assert_flat_surfaces(
                        page, '.settings-detail-panel > .settings-panel, .settings-detail-panel :is(.settings-list__row, .mode-card, .custom-temperature-panel)',
                        f'{name}: {tab_name}',
                    )

                page.get_by_role("button", name="关闭 AI 配置").click()
                page.wait_for_selector(".settings-detail-modal", state="detached")
                prompt_surfaces = open_prompt_manager(page, name)
                time_machine = open_time_machine(page, name)

                page.locator("#settings-reading button").click()
                page.wait_for_selector(".library-data-dialog")
                check_storage(page, name)
                data_surfaces = read_detail_surface_geometry(page)
                assert_detail_surfaces(f"{name}: library", data_surfaces)
                if data_surfaces["sectionCount"] < 3:
                    raise AssertionError(f"{name}: library dialog lost its divided sections: {data_surfaces}")
                for section, title in [('storage', 'storage'), ('reading', 'library-reading'), ('writing', 'library-writing'), ('history', 'library-danger')]:
                    page.locator(f".library-data-dialog [data-section={section}]").click()
                    selector = f'.library-data-dialog > .settings-panel[aria-labelledby="{title}-title"]'
                    page.locator(selector).wait_for()
                    assert_flat_surfaces(page, selector, f'{name}: {section}')
                assert page.locator("[data-history=vocabulary] .btn-danger-ghost").is_disabled()
                page.locator("[data-history=reading] .btn-danger-ghost").click()
                page.wait_for_selector(".settings-page > .dialog-overlay")
                confirm = read_geometry(page)
                assert_geometry(f"{name}: confirmation", confirm)
                page.screenshot(path=str(REPORT_DIR / f"settings-{name}-current.png"), full_page=True)
                report.append({"name": name, "about": about, "onboarding": onboarding, "update": update, "detailSurfaces": detail_surfaces, "promptSurfaces": prompt_surfaces, "timeMachine": time_machine, "dataSurfaces": data_surfaces, "confirmation": confirm})
                page.close()
                check_english_layers(browser, name, width, height)
        finally:
            browser.close()
    print(json.dumps(report, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
