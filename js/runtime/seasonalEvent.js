(function installSeasonalEvent(global) {
    'use strict';
    if (global.AtlasSeasonalEvent) return;

    const config = Object.freeze({
        id: 'christmas-2026', enabled: true,
        group: 'christmas-visual', style: 'assets/christmas-2026/christmas-visual.css'
    });
    let running = false;
    let timer = null;
    let session = null;
    let eligible = false;
    let showOrdinaryTheme = false;
    let status = 'inactive';
    let lastError = null;
    let themeControls = null;
    const motion = global.matchMedia?.('(prefers-reduced-motion: reduce)');

    function isPreview() {
        const location = global.location;
        const local = location && (location.protocol === 'file:'
            || (/^https?:$/.test(location.protocol)
                && ['localhost', '127.0.0.1', '[::1]', '::1'].includes(location.hostname)));
        return !!local && new URLSearchParams(location.search).get('christmasPreview') === '1';
    }

    function isEligible() {
        const now = new Date();
        return config.enabled && (isPreview()
            || (now >= new Date(2026, 11, 22) && now < new Date(2026, 11, 29)));
    }

    function notify() {
        // This text is also available when theme tools have not been lazy-loaded.
        const parent = document.querySelector('#theme-switcher-modal .theme-modal-body');
        if ((status === 'active' || status === 'ordinary' || (status === 'loading' && themeControls)) && parent) {
            if (!themeControls) {
                const notice = document.createElement('div');
                notice.id = 'seasonal-theme-notice';
                const label = document.createElement('p');
                label.setAttribute('role', 'status');
                const action = document.createElement('button');
                action.id = 'seasonal-theme-toggle';
                action.type = 'button';
                action.className = 'btn';
                notice.replaceChildren(label, action);
                parent.prepend(notice);
                themeControls = { notice, label, action };
            }
            const { label, action } = themeControls;
            const ordinary = status === 'ordinary';
            label.textContent = ordinary ? '圣诞活动仍在进行，当前使用普通主题。'
                : status === 'loading' ? '正在加载圣诞皮肤。' : '正在使用圣诞皮肤。选择任意普通主题可立即切换。';
            action.textContent = ordinary ? '使用圣诞皮肤' : '恢复我的主题';
            action.onclick = () => {
                if (!ordinary) useOrdinaryTheme();
                else {
                    showOrdinaryTheme = false;
                    check({ retry: true });
                }
            };
        } else {
            themeControls?.notice.remove();
            themeControls = null;
        }
    }

    function cleanup() {
        const previous = session;
        session = null; // Invalidate every outstanding asynchronous continuation first.
        if (!previous) return;
        previous.abort.abort();
        try { previous.controller?.destroy(); } catch (error) {
            console.warn('[SeasonalEvent] visual cleanup failed:', error);
        }
        previous.host?.remove();
        previous.link?.remove();
        document.body.removeAttribute('data-seasonal-event');
        if (previous.suspended) global.SHUIBackgroundPresentation.resume();
    }

    function fallback(current, error) {
        if (session !== current) return;
        lastError = String(error?.message || error);
        status = 'fallback';
        cleanup();
        notify();
        console.warn('[SeasonalEvent] normal theme retained:', error);
    }

    function loadStyle(current) {
        return new Promise((resolve, reject) => {
            const link = document.createElement('link');
            current.link = link;
            link.rel = 'stylesheet';
            // Match the application's optional script cache-busting convention.
            const url = new URL(config.style, document.baseURI);
            const version = new URLSearchParams(global.location?.search || '').get('v');
            if (version) url.searchParams.set('v', version);
            global.AppDiagnostics?.declareResource(link, { url: config.style, optional: true });
            link.href = url.href;
            let settled = false;
            let timeout;
            function finish(error) {
                if (settled) return;
                settled = true;
                global.clearTimeout(timeout);
                link.onload = link.onerror = null;
                current.abort.signal.removeEventListener('abort', aborted);
                if (error) reject(error); else resolve();
            }
            function aborted() { finish(new Error('Seasonal style load cancelled')); }
            current.abort.signal.addEventListener('abort', aborted, { once: true });
            link.onload = () => finish();
            link.onerror = () => finish(new Error('Optional seasonal stylesheet unavailable'));
            timeout = global.setTimeout(link.onerror, 15000);
            document.head.appendChild(link);
        });
    }

    function updateMotion() {
        if (status !== 'active' || !session) return;
        const current = session;
        try { current.controller.setMotionEnabled(!document.hidden && !motion?.matches); }
        catch (error) { fallback(current, error); }
    }

    async function activate() {
        const current = { abort: new global.AbortController(), suspended: false };
        session = current;
        status = 'loading';
        lastError = null;
        notify();
        try {
            await Promise.all([
                global.AppLazyLoader.ensureGroup(config.group),
                loadStyle(current)
            ]);
            if (session !== current || !running) return;
            // A timer may have been throttled while assets were loading.
            if (!isEligible()) { check(); return; }
            const plugin = global.AtlasSeasonalVisuals?.christmas2026;
            if (typeof plugin?.mount !== 'function') throw new Error('Christmas visual has not been supplied');
            const host = document.createElement('div');
            current.host = host;
            host.id = 'atlas-seasonal-visual';
            host.hidden = true;
            host.setAttribute('aria-hidden', 'true');
            host.style.cssText = 'position:fixed;inset:0;z-index:0;pointer-events:none;overflow:hidden;';
            document.body.prepend(host);
            current.controller = plugin.mount({ host, signal: current.abort.signal, reducedMotion: !!motion?.matches });
            if (typeof current.controller?.destroy !== 'function'
                || typeof current.controller?.setMotionEnabled !== 'function') {
                throw new Error('Seasonal mount must return destroy and setMotionEnabled');
            }
            current.controller.setMotionEnabled(!document.hidden && !motion?.matches);
            // Do not remove the ordinary background until visual setup succeeds.
            current.suspended = true;
            global.SHUIBackgroundPresentation.suspend();
            document.body.setAttribute('data-seasonal-event', config.id);
            host.hidden = false;
            status = 'active';
            notify();
        } catch (error) { fallback(current, error); }
    }

    function check(options) {
        if (!running) return;
        const next = isEligible();
        const entered = next && !eligible;
        eligible = next;
        if (!next) {
            showOrdinaryTheme = false;
            status = 'inactive';
            cleanup();
            notify();
        } else if (showOrdinaryTheme) {
            if (status !== 'ordinary') {
                status = 'ordinary';
                cleanup();
                notify();
            }
        } else if (!session && (entered || options?.retry === true)) {
            // Missing art should not generate repeated requests/warnings every minute.
            void activate();
        }
        updateMotion();
        global.clearTimeout(timer);
        const now = new Date();
        const midnight = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1);
        timer = global.setTimeout(check, Math.min(60000, Math.max(1, midnight - now)));
    }

    function useOrdinaryTheme() {
        if (!running) return false;
        if (!isEligible()) {
            const resumed = session?.suspended === true;
            if (eligible) check();
            return resumed;
        }
        showOrdinaryTheme = true;
        check();
        return true;
    }

    function start() {
        if (running || !document.body) return;
        running = true;
        eligible = false;
        document.addEventListener('visibilitychange', check);
        global.addEventListener('focus', check);
        motion?.addEventListener('change', updateMotion);
        check();
    }

    function stop() {
        running = false;
        eligible = false;
        global.clearTimeout(timer);
        timer = null;
        document.removeEventListener('visibilitychange', check);
        global.removeEventListener('focus', check);
        motion?.removeEventListener('change', updateMotion);
        status = 'inactive';
        cleanup();
        notify();
    }

    global.AtlasSeasonalEvent = Object.freeze({
        getState: () => ({ id: config.id, eligible, status, preview: isPreview(), error: lastError }),
        useOrdinaryTheme,
        refresh: () => check({ retry: true }),
        destroy() {
            stop();
            document.removeEventListener('DOMContentLoaded', start);
            global.removeEventListener('pagehide', stop);
            global.removeEventListener('pageshow', start);
        }
    });
    global.addEventListener('pagehide', stop);
    global.addEventListener('pageshow', start);
    if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start, { once: true });
    else start();
})(typeof window !== 'undefined' ? window : this);
