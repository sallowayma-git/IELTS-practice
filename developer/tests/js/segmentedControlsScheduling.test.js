import assert from 'node:assert/strict';
import test from 'node:test';
import fs from 'node:fs';
import vm from 'node:vm';

test('segmented indicators coalesce requests, read before writing, and track programmatic view changes', () => {
    const frames = [], operations = [], observers = [], events = new Map();
    let hidden = false;
    const controls = [0, 1].map(i => {
        const indicator = { style: new Proxy({}, {
            set(target, key, value) { operations.push(`write-${i}`); target[key] = value; return true; }
        }) };
        const button = {
            get offsetWidth() { operations.push(`read-${i}`); return hidden ? 0 : 80; },
            get offsetLeft() { operations.push(`read-${i}`); return 4; }
        };
        return { querySelector: selector => selector === '.shui-segmented-indicator' ? indicator : button };
    });
    const sandbox = { global: null,
        document: { body: {}, querySelectorAll: () => controls },
        requestAnimationFrame: fn => { frames.push(fn); return frames.length; },
        addEventListener: (name, fn) => events.set(name, fn),
        MutationObserver: class { constructor(fn) { observers.push(fn); } observe() {} }
    };
    sandbox.global = sandbox;
    vm.createContext(sandbox);
    const source = fs.readFileSync(new URL('../../../js/presentation/indexInteractions.js', import.meta.url), 'utf8');
    const start = source.indexOf('    function setupSegmentedControls()');
    const end = source.indexOf('    function getLicenseModal()', start);
    vm.runInContext(source.slice(start, end) + '\nsetupSegmentedControls();', sandbox);
    for (let i = 0; i < 20; i++) sandbox.updateSegmentedIndicators();
    events.get('resize')();
    assert.equal(frames.length, 1);
    frames.shift()();
    assert.ok(operations.lastIndexOf('read-1') < operations.indexOf('write-0'));
    assert.equal(frames.length, 0);
    operations.length = 0;
    sandbox.updateSegmentedIndicators(); frames.shift()();
    assert.ok(!operations.some(op => op.startsWith('write')), 'unchanged geometry does not mutate styles');
    hidden = true;
    observers[0]([{ type: 'attributes', target: { matches: () => true } }]);
    assert.equal(frames.length, 1, 'programmatic navigation schedules hidden control remeasurement');
    frames.shift()();
    operations.length = 0;
    observers[0]([{ type: 'childList', target: { closest: () => controls[0] },
        addedNodes: [{ classList: { contains: () => true } }], removedNodes: [] }]);
    assert.equal(frames.length, 0, 'inserting our own indicator must not create a follow-up layout pass');
});
