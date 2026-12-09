#!/usr/bin/env python3
"""Capture subscription UX states against the in-page mock on a loopback Vite server."""

import argparse
from pathlib import Path
import subprocess
import time
from urllib.parse import urlencode, urlparse

from packaged_tauri_flow import Driver, pick_ports
from webdriver_select import select_native_driver

REPORT_DIR = Path(__file__).resolve().parent / "reports" / "subscription"


def wait(driver, script, args=(), timeout=18):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        result = driver.script(script, list(args))
        if result:
            return result
        time.sleep(0.1)
    raise RuntimeError(f"Subscription UI did not reach expected state: {args or script}")


def click(driver, label, inside_dialog=True):
    return wait(driver, """
        const root = arguments[1] ? document.querySelector('dialog[open]') : document;
        const control = [...(root?.querySelectorAll('button, a') ?? [])].find(element =>
          element.textContent.trim() === arguments[0] && !element.disabled && element.getClientRects().length);
        if (!control) return false;
        control.click();
        return true;
    """, (label, inside_dialog))


def dialog_has(driver, label):
    return wait(driver, "return document.querySelector('dialog[open]')?.innerText.includes(arguments[0]);", (label,))


def open_settings(driver, origin, scenario=None):
    search = "?" + urlencode({"mockSubscription": scenario}) if scenario else ""
    driver.url(f"{origin}/{search}#/settings")
    click(driver, "供应商登录", inside_dialog=False)
    dialog_has(driver, "ChatGPT（Codex 订阅）")


def consent(driver):
    click(driver, "登录")
    dialog_has(driver, "账号可能被限制")
    click(driver, "接受风险并继续")


def capture(driver, name):
    path = REPORT_DIR / f"{name}.png"
    driver.screenshot(path)
    print(path)


def verify_api_key_recovery(driver):
    click(driver, "改用 API Key 配置 →")
    wait(driver, """
        return !document.querySelector('dialog[open]') &&
          [...document.querySelectorAll('h3')].some(h => h.textContent.trim() === '新建配置' && h.getClientRects().length);
    """)


def verify_repeated_api_key_setup(driver, origin):
    driver.url(f"{origin}/#/settings?setup=api-key&kept=1#api")
    for attempt in range(2):
        wait(driver, """
            const panel = document.querySelector('.settings-detail-panel');
            return panel?.innerText.includes('新建配置') && !location.hash.includes('setup=');
        """)
        if attempt == 0:
            wait(driver, "return location.hash.includes('kept=1') && location.hash.endsWith('#api');")
            driver.script("document.querySelector('.settings-detail-close').click();")
            driver.script("""
                window.dispatchEvent(new CustomEvent('atlas:api-key-recovery', { detail: '订阅需要重新登录' }));
            """)
            click(driver, '改用 API Key 配置 →', inside_dialog=False)


def verify_writing_recovery_in_history(driver, origin):
    for attempt_id, shows_recovery in [('writing-attempt-05', False), ('writing-attempt-02', True)]:
        driver.url(f'{origin}/?mockSubscription=degraded_writing#/result/{attempt_id}')
        wait(driver, """
            const warning = document.querySelector('.degraded-note');
            const score = Number(document.querySelector('.score-total')?.textContent);
            return !!warning && score >= 5 && !!warning.querySelector('a') === arguments[0];
        """, (shows_recovery,))
    click(driver, '改用 API Key 配置 →', inside_dialog=False)
    wait(driver, "return document.querySelector('.settings-detail-panel')?.innerText.includes('新建配置');")


def verify_late_evaluation_stays_in_settings(driver, origin):
    for settings_result in ('pending', 'committed', 'aborted'):
        driver.url(f'{origin}/#/settings')
        wait(driver, "return !!document.querySelector('.settings-page') && !!window.__TAURI_INTERNALS__?.invoke;")
        driver.script("""
            const bridge = window.__TAURI_INTERNALS__;
            const invoke = bridge.invoke;
            const router = document.querySelector('#app').__vue_app__.config.globalProperties.$router;
            const removeGuard = router.beforeEach(to => {
              if (to.name !== 'Settings' || to.query.setup !== 'api-key') return;
              return new Promise(resolve => {
                window.finishMockSettingsNavigation = allow => {
                  removeGuard();
                  resolve(allow);
                };
              });
            });
            bridge.invoke = (command, args) => {
              if (command === 'writing_get_evaluation') {
                return Promise.resolve({ ok: true, data: { id: 'mock-delayed-evaluation', status: 'completed' } });
              }
              if (command === 'writing_list_evaluation_events') {
                return new Promise(resolve => {
                  window.finishMockEvaluation = () => {
                    bridge.invoke = invoke;
                    resolve({ ok: true, data: [{ eventType: 'completed', sequence: 1 }] });
                  };
                });
              }
              return invoke(command, args);
            };
            location.hash = '#/evaluating/writing-attempt-02?startError=ai.subscription.needs_relogin';
        """)
        wait(driver, "return typeof window.finishMockEvaluation === 'function';")
        click(driver, '改用 API Key 配置 →', inside_dialog=False)
        wait(driver, "return location.hash.startsWith('#/evaluating') && typeof window.finishMockSettingsNavigation === 'function';")
        if settings_result == 'committed':
            driver.script("window.finishMockSettingsNavigation(true);")
            wait(driver, "return document.querySelector('.settings-detail-panel')?.innerText.includes('新建配置');")
            result = driver.call("POST", f"/session/{driver.sid}/execute/async", {
                "script": """
                    const done = arguments[0];
                    window.finishMockEvaluation();
                    setTimeout(() => done(location.hash), 500);
                """,
                "args": [],
            })
            assert result["value"].startswith("#/settings"), result
            continue

        driver.script("window.finishMockEvaluation();")
        wait(driver, "return document.querySelector('.evaluating-page [role=progressbar]')?.getAttribute('aria-valuenow') === '100';")
        driver.script("window.finishMockSettingsNavigation(arguments[0]);", [settings_result == 'pending'])
        if settings_result == 'aborted':
            wait(driver, "return location.hash.startsWith('#/result/');")
            continue
        wait(driver, "return document.querySelector('.settings-detail-panel')?.innerText.includes('新建配置');")
        wait(driver, "return location.hash.startsWith('#/settings') && !location.hash.includes('setup=');")


def verify(driver, origin):
    open_settings(driver, origin, "slow")
    capture(driver, "provider-list")
    click(driver, "登录")
    dialog_has(driver, "账号可能被限制")
    capture(driver, "risk-confirmation")
    click(driver, "接受风险并继续")
    click(driver, "浏览器登录")
    dialog_has(driver, "已在浏览器打开登录页")
    capture(driver, "browser-login")
    click(driver, "取消登录")

    open_settings(driver, origin, "paste")
    consent(driver)
    click(driver, "浏览器登录")
    dialog_has(driver, "粘贴回调地址")
    capture(driver, "pasted-callback")
    wait(driver, """
        const input = document.querySelector('dialog[open] input');
        if (!input) return false;
        input.value = 'http://localhost:1455/auth/callback?code=mock&state=mock';
        input.dispatchEvent(new Event('input', { bubbles: true }));
        return true;
    """)
    click(driver, "提交回调")
    dialog_has(driver, "learner@example.test")
    capture(driver, "signed-in-account")
    click(driver, "选择模型")
    dialog_has(driver, "刷新模型列表")
    click(driver, "保存模型")
    click(driver, "设为默认")
    click(driver, "测试")
    dialog_has(driver, "连接测试通过")

    open_settings(driver, origin, "slow")
    consent(driver)
    click(driver, "设备码登录")
    dialog_has(driver, "DEMO-7419")
    capture(driver, "device-code")
    click(driver, "取消登录")

    errors = (
        ("needs_relogin", "订阅需要重新登录"),
        ("quota_exhausted", "ChatGPT 额度已用完"),
        ("backend_rejected", "订阅后端拒绝了请求"),
    )
    for mode, message in errors:
        open_settings(driver, origin, mode)
        click(driver, "测试")
        dialog_has(driver, message)
        capture(driver, mode)
        verify_api_key_recovery(driver)

    open_settings(driver, origin, "login_failed")
    consent(driver)
    click(driver, "浏览器登录")
    dialog_has(driver, "授权服务器拒绝了登录请求")
    capture(driver, "login_failed")
    verify_api_key_recovery(driver)
    driver.script("location.hash = '#/history'; return location.hash;")
    wait(driver, "return !!document.querySelector('.history-page')?.getClientRects().length;")

    verify_repeated_api_key_setup(driver, origin)
    verify_writing_recovery_in_history(driver, origin)
    verify_late_evaluation_stays_in_settings(driver, origin)

    open_settings(driver, origin, 'relogin_refresh_failure')
    click(driver, '测试')
    dialog_has(driver, '订阅需要重新登录')
    click(driver, '重新登录')
    click(driver, '浏览器登录')
    dialog_has(driver, '无法读取订阅账号')
    dialog_has(driver, '已连接')
    wait(driver, "return !document.querySelector('dialog[open]').innerText.includes('订阅需要重新登录');")
    click(driver, '重新登录')
    click(driver, '浏览器登录')
    wait(driver, """
        const root = document.querySelector('dialog[open]');
        const retry = [...root.querySelectorAll('button')].find(button => button.textContent.trim() === '重新读取账号');
        return retry?.disabled && root.innerText.includes('浏览器登录');
    """)
    dialog_has(driver, '已在浏览器打开登录页')
    wait(driver, """
        const root = document.querySelector('dialog[open]');
        return [...root.querySelectorAll('button')].some(button => button.textContent.trim() === '重新读取账号' && button.disabled);
    """)
    click(driver, '取消登录')
    wait(driver, """
        const root = document.querySelector('dialog[open]');
        const retry = [...root.querySelectorAll('button')].find(button => button.textContent.trim() === '重新读取账号');
        return retry?.disabled && root.innerText.includes('浏览器登录');
    """)
    click(driver, '重新读取账号')
    wait(driver, "return !document.querySelector('dialog[open]').innerText.includes('无法读取订阅账号');")
    click(driver, '返回')
    wait(driver, """
        const root = document.querySelector('dialog[open]');
        return [...root.querySelectorAll('button')].some(button => button.textContent.trim() === '登录' && !button.disabled);
    """)
    click(driver, '重新登录')
    dialog_has(driver, '浏览器登录')
    click(driver, '退出')
    wait(driver, """
        const root = document.querySelector('dialog[open]');
        return !root.querySelector('[data-subscription-account]')
          && [...root.querySelectorAll('button')].some(button => button.textContent.trim() === '登录' && !button.disabled);
    """)

    open_settings(driver, origin, 'quick_cancel')
    consent(driver)
    click(driver, '浏览器登录')
    dialog_has(driver, '已在浏览器打开登录页')
    click(driver, '关闭')
    click(driver, '供应商登录', inside_dialog=False)
    click(driver, '登录')
    click(driver, '浏览器登录')
    dialog_has(driver, '已在浏览器打开登录页')
    wait(driver, "return !document.querySelector('dialog[open]').innerText.includes('粘贴回调地址');")
    print("Subscription mock UI checks passed")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--url", default="http://127.0.0.1:4318")
    args = parser.parse_args()
    target = urlparse(args.url)
    if target.scheme != "http" or target.hostname not in {"127.0.0.1", "localhost"}:
        parser.error("the mock UI must be served on a loopback HTTP address")
    driver_path = select_native_driver().path
    port, _ = pick_ports(None)
    driver = Driver(f"http://127.0.0.1:{port}")
    process = subprocess.Popen([driver_path, f"--port={port}"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                               creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    try:
        deadline = time.monotonic() + 10
        while True:
            try:
                driver.call("GET", "/status", timeout_seconds=1)
                break
            except OSError:
                if time.monotonic() > deadline:
                    raise
                time.sleep(0.1)
        result = driver.call("POST", "/session", {"capabilities": {"alwaysMatch": {
            "browserName": "MicrosoftEdge",
            "ms:edgeOptions": {"args": ["--headless=new", "--window-size=1440,1024", "--no-first-run", "--disable-background-networking"]},
        }}})
        driver.sid = result["value"]["sessionId"]
        verify(driver, args.url.rstrip("/"))
    finally:
        driver.close()
        process.terminate()
        process.wait(timeout=5)


if __name__ == "__main__":
    main()
