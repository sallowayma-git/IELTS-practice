import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import test from 'node:test';

const source = fs.readFileSync(new URL('../../../js/theme-switcher.js', import.meta.url), 'utf8');

function harness(theme) {
    const attributes = new Map([['data-theme', theme]]);
    const classes = new Set(['hero-body', 'theme-blue', 'blue-dark-mode']);
    const background = 'ascii-flower';
    const preferences = { theme, portal: { mode: 'internal', theme }, background };
    const document = {
        readyState: 'loading',
        documentElement: {
            setAttribute(name, value) { attributes.set(name, value); },
            removeAttribute(name) { attributes.delete(name); }
        },
        body: { classList: { remove(...names) { names.forEach(name => classes.delete(name)); } } },
        addEventListener() {},
        getElementById() { return null; },
        querySelector() { return null; }
    };
    const window = { AppData: { ready: Promise.resolve(), preferences: {
        async getTheme() { return preferences.theme; },
        async setTheme(value) { preferences.theme = value; },
        async getThemePortal() { return preferences.portal; },
        async setThemePortal(value) { preferences.portal = value; }
    } } };
    const context = vm.createContext({ document, window, console });
    vm.runInContext(source, context);
    return { attributes, classes, preferences, context };
}

test('startup retires a saved coastal theme without changing the current background', async () => {
    const h = harness('blue');
    await vm.runInContext('initializeThemeSwitcher()', h.context);
    assert.equal(h.attributes.has('data-theme'), false);
    assert.deepEqual([...h.classes], ['hero-body']);
    assert.equal(h.preferences.theme, 'default');
    assert.equal(h.preferences.portal.theme, 'default');
    assert.equal(h.preferences.portal.mode, 'internal');
    assert.equal(h.preferences.background, 'ascii-flower');
});

test('stale coastal selection falls back to the glass default', async () => {
    const h = harness('blue');
    vm.runInContext("applyTheme('blue')", h.context);
    await Promise.resolve();
    assert.equal(h.attributes.has('data-theme'), false);
    assert.deepEqual([...h.classes], ['hero-body']);
    assert.equal(h.preferences.theme, 'default');
    assert.equal(h.preferences.portal.theme, 'default');
});

test('startup preserves other saved theme preferences', async () => {
    const h = harness('heroui');
    const portal = h.preferences.portal;
    await vm.runInContext('initializeThemeSwitcher()', h.context);
    assert.equal(h.attributes.get('data-theme'), 'heroui');
    assert.equal(h.preferences.theme, 'heroui');
    assert.equal(h.preferences.portal, portal);
    assert.equal(h.preferences.background, 'ascii-flower');
});
