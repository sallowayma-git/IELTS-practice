import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import { test } from 'node:test';

const source = fs.readFileSync(new URL('../../../js/runtime/seasonalEvent.js', import.meta.url), 'utf8');
const settle = async () => { for (let i = 0; i < 12; i++) await Promise.resolve(); };

function harness({ date = new Date(2026, 11, 25), url = 'https://example.com/index.html',
    plugin = true, failLoad = false, pendingScript = false, pendingStyle = false, hidden = false,
    reducedMotion = false, mountError = false, motionError = false, destroyError = false } = {}) {
    let now = date;
    class ClockDate extends Date {
        constructor(...args) { super(...(args.length ? args : [now.getTime()])); }
        static now() { return now.getTime(); }
    }
    const nodes = new Set();
    class Element {
        constructor(tag) { this.tag = tag; this.attributes = new Map(); this.style = {}; }
        setAttribute(name, value) { this.attributes.set(name, value); }
        removeAttribute(name) { this.attributes.delete(name); }
        prepend(node) { nodes.add(node); }
        replaceChildren(...children) { this.children = children; }
        appendChild(node) {
            nodes.add(node);
            if (node.tag === 'link' && !pendingStyle) queueMicrotask(() => node.onload?.());
        }
        remove() { nodes.delete(this); }
    }
    function eventTarget() {
        const listeners = new Map();
        return {
            listeners,
            addEventListener(name, fn) { if (!listeners.has(name)) listeners.set(name, new Set()); listeners.get(name).add(fn); },
            removeEventListener(name, fn) { listeners.get(name)?.delete(fn); },
            emit(name) { for (const fn of [...(listeners.get(name) || [])]) fn(); }
        };
    }
    const body = new Element('body');
    const noticeParent = new Element('section');
    const document = {
        ...eventTarget(), body, head: new Element('head'), baseURI: url, readyState: 'complete', hidden,
        createElement: tag => new Element(tag),
        getElementById: id => [...nodes].find(node => node.id === id),
        querySelector: () => noticeParent
    };
    let timerId = 0;
    const timers = new Map();
    const groups = [];
    const motions = [];
    const warnings = [];
    let mounts = 0;
    let destroys = 0;
    let suspended = 0;
    let resumed = 0;
    let context;
    let resolveScript;
    const script = new Promise(resolve => { resolveScript = resolve; });
    const motion = { ...eventTarget(), matches: reducedMotion };
    const window = {
        ...eventTarget(), location: new URL(url), AbortController,
        setTimeout(fn, delay) { const id = ++timerId; timers.set(id, { fn, delay }); return id; },
        clearTimeout: id => timers.delete(id),
        matchMedia: () => motion,
        SHUIBackgroundPresentation: { suspend() { suspended++; }, resume() { resumed++; } },
        AppLazyLoader: { async ensureGroup(group) {
            groups.push(group);
            if (failLoad) throw new Error('script missing');
            if (pendingScript) await script;
        } },
        AtlasSeasonalVisuals: plugin ? { christmas2026: {
            mount(value) {
                mounts++;
                context = value;
                if (mountError) throw new Error('mount failed');
                return {
                    setMotionEnabled(enabled) { if (motionError) throw new Error('motion failed'); motions.push(enabled); },
                    destroy() { destroys++; if (destroyError) throw new Error('destroy failed'); }
                };
            }
        } } : {}
    };
    const sandbox = vm.createContext({ window, document, Date: ClockDate, URL, URLSearchParams,
        console: { warn: (...args) => warnings.push(args) } });
    vm.runInContext(source, sandbox);
    return {
        window, document, nodes, groups, timers, motion, motions, warnings, resolveScript,
        get context() { return context; },
        get mounts() { return mounts; }, get destroys() { return destroys; },
        get suspended() { return suspended; }, get resumed() { return resumed; },
        get state() { return window.AtlasSeasonalEvent.getState(); },
        setDate(value) { now = value; },
        check() { window.emit('focus'); },
        toggle() { document.getElementById('seasonal-theme-notice').children[1].onclick(); },
        evaluateAgain() { vm.runInContext(source, sandbox); }
    };
}

test('manual theme takes priority until the user picks Christmas again or eligibility ends', async () => {
    const h = harness(); await settle();
    h.toggle();
    assert.equal(h.state.status, 'ordinary');
    assert.equal(h.state.eligible, true);
    assert.equal(h.destroys, 1);
    assert.equal(h.resumed, 1);
    h.check();
    h.window.AtlasSeasonalEvent.refresh();
    h.window.emit('pagehide');
    h.window.emit('pageshow');
    await settle();
    assert.equal(h.state.status, 'ordinary');
    assert.equal(h.mounts, 1);
    h.toggle(); await settle();
    assert.equal(h.state.status, 'active');
    assert.equal(h.mounts, 2);
    assert.equal(h.suspended, 2);
    h.setDate(new Date(2026, 11, 29)); h.check();
    assert.equal(h.state.status, 'inactive');
    assert.equal(h.nodes.size, 0);
});

test('manual choice cancels an in-flight seasonal activation', async () => {
    const h = harness({ pendingScript: true });
    h.window.AtlasSeasonalEvent.useOrdinaryTheme();
    h.resolveScript(); await settle();
    assert.equal(h.state.status, 'ordinary');
    assert.equal(h.mounts, 0);
    assert.equal(h.suspended, 0);
});

test('local date window includes Dec 22–28 only in 2026; outside it loads no artwork', async () => {
    for (const [date, expected] of [
        [new Date(2026, 11, 21, 23, 59, 59, 999), false],
        [new Date(2026, 11, 22), true], [new Date(2026, 11, 25), true],
        [new Date(2026, 11, 28, 23, 59, 59, 999), true],
        [new Date(2026, 11, 29), false], [new Date(2027, 11, 25), false]
    ]) {
        const h = harness({ date }); await settle();
        assert.equal(h.state.status, expected ? 'active' : 'inactive', date.toString());
        assert.equal(h.groups.length, expected ? 1 : 0);
        assert.equal([...h.nodes].filter(node => node.tag === 'link').length, expected ? 1 : 0);
        h.window.AtlasSeasonalEvent.destroy();
    }
});

test('preview is accepted only on file and local loopback origins', async () => {
    for (const [base, accepted] of [
        ['file:///F:/index.html', true], ['http://localhost:8000/', true],
        ['http://127.0.0.1/', true], ['http://[::1]/', true],
        ['https://example.com/', false], ['https://localhost.example.com/', false],
        ['https://example.com/?redirect=localhost&', false]
    ]) {
        const h = harness({ date: new Date(2026, 5, 1), url: base + (base.includes('?') ? '&' : '?') + 'christmasPreview=1' });
        await settle();
        assert.equal(h.state.preview, accepted);
        assert.equal(h.state.status, accepted ? 'active' : 'inactive');
        h.window.AtlasSeasonalEvent.destroy();
    }
});

test('midnight activation and expiry clean resources and resume ordinary presentation', async () => {
    const h = harness({ date: new Date(2026, 11, 21, 23, 59, 59) });
    assert.equal([...h.timers.values()][0].delay, 1000);
    h.setDate(new Date(2026, 11, 22)); h.check(); await settle();
    assert.equal(h.mounts, 1); assert.equal(h.suspended, 1);
    assert.equal(h.document.body.attributes.get('data-seasonal-event'), 'christmas-2026');
    h.check(); h.check(); await settle();
    assert.equal(h.mounts, 1);
    h.setDate(new Date(2026, 11, 29)); h.check();
    assert.equal(h.state.status, 'inactive');
    assert.equal(h.destroys, 1); assert.equal(h.resumed, 1);
    assert.equal(h.context.signal.aborted, true);
    assert.equal(h.nodes.size, 0);
    assert.equal(h.document.body.attributes.has('data-seasonal-event'), false);
});

test('missing plugin and script/style/mount/motion failures retain normal background without automatic retry', async () => {
    for (const options of [{ plugin: false }, { failLoad: true }, { mountError: true }, { motionError: true }, { pendingStyle: true }]) {
        const h = harness(options);
        if (options.pendingStyle) [...h.nodes].find(node => node.tag === 'link').onerror();
        await settle();
        assert.equal(h.state.status, 'fallback');
        assert.ok(h.state.error);
        assert.equal(h.suspended, 0);
        assert.equal(h.nodes.size, 0);
        h.check(); await settle();
        assert.equal(h.groups.length, 1);
        h.window.AtlasSeasonalEvent.destroy();
    }
});

test('late script or stylesheet cannot mount after expiry or destroy', async () => {
    for (const action of ['expire', 'destroy']) {
        const h = harness({ pendingScript: true, pendingStyle: true });
        const link = [...h.nodes].find(node => node.tag === 'link');
        const lateLoad = link.onload;
        if (action === 'expire') { h.setDate(new Date(2026, 11, 29)); h.check(); }
        else h.window.AtlasSeasonalEvent.destroy();
        h.resolveScript(); lateLoad(); await settle();
        assert.equal(h.mounts, 0);
        assert.equal(h.nodes.size, 0);
        assert.equal(h.state.status, 'inactive');
    }
});

test('eligibility is checked again after slow load even before a timer fires', async () => {
    const h = harness({ pendingScript: true });
    h.setDate(new Date(2026, 11, 29)); h.resolveScript(); await settle();
    assert.equal(h.mounts, 0);
    assert.equal(h.state.status, 'inactive');
    assert.equal(h.nodes.size, 0);
});

test('visibility and motion preference changes pause and resume plugin animation', async () => {
    const h = harness({ hidden: true }); await settle();
    assert.deepEqual(h.motions, [false]);
    h.document.hidden = false; h.document.emit('visibilitychange');
    assert.equal(h.motions.at(-1), true);
    h.motion.matches = true; h.motion.emit('change');
    assert.equal(h.motions.at(-1), false);
    h.motion.matches = false; h.motion.emit('change');
    assert.equal(h.motions.at(-1), true);
});

test('reinitialization, pagehide/pageshow and explicit destroy do not leak resources', async () => {
    const h = harness({ destroyError: true }); await settle();
    h.evaluateAgain(); h.check(); await settle();
    assert.equal(h.mounts, 1); assert.equal(h.timers.size, 1);
    h.window.emit('pagehide');
    assert.equal(h.resumed, 1); assert.equal(h.timers.size, 0); assert.equal(h.nodes.size, 0);
    h.window.emit('pageshow'); await settle();
    assert.equal(h.mounts, 2); assert.equal(h.timers.size, 1);
    h.window.AtlasSeasonalEvent.destroy(); h.window.AtlasSeasonalEvent.destroy();
    assert.equal(h.resumed, 2); assert.equal(h.timers.size, 0); assert.equal(h.nodes.size, 0);
    for (const listeners of [h.window.listeners, h.document.listeners, h.motion.listeners]) {
        for (const values of listeners.values()) assert.equal(values.size, 0);
    }
});

test('a supplied plugin can be explicitly retried after missing-art fallback', async () => {
    const h = harness({ plugin: false }); await settle();
    h.window.AtlasSeasonalVisuals.christmas2026 = { mount: () => ({ destroy() {}, setMotionEnabled() {} }) };
    h.window.AtlasSeasonalEvent.refresh(); await settle();
    assert.equal(h.state.status, 'active');
});
