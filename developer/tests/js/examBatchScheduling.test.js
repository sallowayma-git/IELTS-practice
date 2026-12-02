import assert from 'node:assert/strict';
import test from 'node:test';
import fs from 'node:fs';
import vm from 'node:vm';

function fixture() {
    let clock = 0, active = true, connected = true;
    let mutation;
    const frames = [], timers = [], listeners = new Map();
    const cards = [];
    const document = {
        hidden: false,
        createDocumentFragment: () => ({ appendChild: card => cards.push(card) }),
        addEventListener: (name, fn) => listeners.set(name, fn),
        removeEventListener: (name, fn) => { if (listeners.get(name) === fn) listeners.delete(name); }
    };
    let disconnected = false;
    const sandbox = { document, console, window: null,
        performance: { now: () => clock },
        requestAnimationFrame: fn => { frames.push(fn); return fn; },
        cancelAnimationFrame: fn => { const i = frames.indexOf(fn); if (i >= 0) frames.splice(i, 1); },
        setTimeout: fn => { timers.push(fn); return fn; },
        clearTimeout: fn => { const i = timers.indexOf(fn); if (i >= 0) timers.splice(i, 1); },
        MutationObserver: class {
            constructor(fn) { mutation = fn; }
            observe() {}
            disconnect() { disconnected = true; }
        }
    };
    sandbox.window = sandbox;
    vm.createContext(sandbox);
    vm.runInContext(fs.readFileSync(new URL('../../../js/views/legacyViewBundle.js', import.meta.url), 'utf8'), sandbox);
    const view = new sandbox.LegacyExamListView();
    view._createExamElement = (_, i) => { clock += 2; return { index: i }; };
    const owner = { classList: { contains: () => active } };
    const list = { get isConnected() { return connected; }, closest: () => owner, appendChild() {} };
    return { view, list, cards, frames, timers, listeners, document,
        setActive(value) { active = value; mutation(); },
        detach() { connected = false; },
        get disconnected() { return disconnected; },
        frame() { frames.shift()?.(); }, task() { timers.shift()?.(); }
    };
}

test('exam batches yield a paint and obey the time budget, then finish all cards', () => {
    const f = fixture();
    f.view._renderBatched(Array(45).fill({}), f.list, {});
    f.frame();
    assert.equal(f.cards.length, 0, 'card creation must run after the animation callback');
    f.task();
    assert.equal(f.cards.length, 3, 'slow cards must not consume an entire 20-card batch');
    while (f.frames.length || f.timers.length) { f.frame(); f.task(); }
    assert.deepEqual(f.cards.map(card => card.index), Array.from({ length: 45 }, (_, i) => i));
    assert.equal(f.listeners.size, 0);
    assert.equal(f.disconnected, true);
    assert.equal(f.view._cancelBatchRender, null);
});

test('leaving Browse pauses connected lists and returning resumes without losing cards', () => {
    const f = fixture();
    f.view._renderBatched(Array(25).fill({}), f.list, {});
    f.frame(); f.task();
    f.setActive(false);
    f.frame(); f.task();
    assert.equal(f.cards.length, 3);
    assert.equal(f.frames.length + f.timers.length, 0);
    f.setActive(true);
    while (f.frames.length || f.timers.length) { f.frame(); f.task(); }
    assert.equal(f.cards.length, 25);
});

test('hidden documents pause work and replacing a list cancels outstanding callbacks', () => {
    const f = fixture();
    f.document.hidden = true;
    f.view._renderBatched(Array(25).fill({}), f.list, {});
    assert.equal(f.frames.length, 0);
    f.document.hidden = false;
    f.listeners.get('visibilitychange')();
    f.frame();
    f.view._cancelBatchRender();
    f.task();
    assert.equal(f.cards.length, 0);
    assert.equal(f.listeners.size, 0);
    assert.equal(f.timers.length, 0);
    assert.equal(f.disconnected, true);
});

test('detached lists release their observers and listeners', () => {
    const f = fixture();
    f.view._renderBatched(Array(25).fill({}), f.list, {});
    f.detach();
    f.frame(); f.task();
    assert.equal(f.cards.length, 0);
    assert.equal(f.disconnected, true);
    assert.equal(f.listeners.size, 0);
});
