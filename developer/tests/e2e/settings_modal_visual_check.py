import json
import os
from pathlib import Path

from playwright.sync_api import sync_playwright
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
        invoke: async (command) => {
          if (command === 'list_settings') return { ok: true, data: [] };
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
          if (command === 'writing_topic_statistics') return { ok: true, data: { total: 0, byTaskType: [] } };
          if (command === 'get_app_info') return { name: 'ielts-evo-tauri', version: '0.1.0', tauriVersion: '2', productName: 'IELTS EVO', host: 'tauri' };
          if (command === 'list_backups') return { ok: true, data: [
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


def open_time_machine(page, name):
    page.locator('[data-settings-open="time-machine"]').click()
    page.wait_for_selector(".time-machine-dialog .settings-list__row")
    row = page.locator(".time-machine-dialog .settings-list__row")
    if row.get_by_text("手动导出", exact=True).count() != 1:
        raise AssertionError(f"{name}: a manual IELTS EVO export has the wrong restore-point label")
    geometry = {"points": row.count(), "automatic": row.get_by_text("自动保存", exact=True).count()}
    restorable = row.get_by_role("button", name="恢复到此时间点").count()
    if geometry["automatic"] < 1 or restorable != geometry["points"]:
        raise AssertionError(f"{name}: an automatic save is missing or cannot be restored: {geometry}")
    page.get_by_role("button", name="关闭时光机").click()
    page.wait_for_selector(".time-machine-dialog", state="detached")
    return geometry


def main():
    REPORT_DIR.mkdir(parents=True, exist_ok=True)
    report = []
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(headless=True)
        try:
            for name, width, height in CASES:
                page = browser.new_page(viewport={"width": width, "height": height})
                install_tauri_mock(page)
                page.goto(f"{BASE_URL}/#/settings", wait_until="networkidle")
                page.wait_for_selector(".settings-page #show-onboarding-btn")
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
                if not onboarding["inViewport"] or not onboarding["progress"].startswith("1 /"):
                    raise AssertionError(f"{name}: guided tour card is wrong: {onboarding}")
                page.keyboard.press("Escape")
                page.wait_for_selector("[data-guided-tour]", state="detached")
                assert_document_unlocked(page, name)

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
                data_surfaces = read_detail_surface_geometry(page)
                assert_detail_surfaces(f"{name}: library", data_surfaces)
                if data_surfaces["sectionCount"] < 3:
                    raise AssertionError(f"{name}: library dialog lost its divided sections: {data_surfaces}")
                assert_flat_surfaces(
                    page, '.library-data-dialog > .settings-panel, .library-data-dialog :is(.settings-list__row, .mode-card, .custom-temperature-panel)',
                    f'{name}: library',
                )

                page.locator(".library-data-dialog .danger-zone .btn-danger").first.click()
                page.wait_for_selector(".settings-page > .dialog-overlay")
                confirm = read_geometry(page)
                assert_geometry(f"{name}: confirmation", confirm)
                page.screenshot(path=str(REPORT_DIR / f"settings-{name}-current.png"), full_page=True)
                report.append({"name": name, "about": about, "onboarding": onboarding, "update": update, "detailSurfaces": detail_surfaces, "promptSurfaces": prompt_surfaces, "timeMachine": time_machine, "dataSurfaces": data_surfaces, "confirmation": confirm})
                page.close()
        finally:
            browser.close()
    print(json.dumps(report, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
