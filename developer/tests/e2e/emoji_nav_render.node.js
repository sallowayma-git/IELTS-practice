// Isolated rendering fixture: no user storage or external services.
import fs from 'node:fs';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';

const root = new URL('../../../', import.meta.url);
const browser = await chromium.launch({ headless: true });
try {
    const page = await browser.newPage();
    // Load the real cascade, including legacy behavior classes and theme tokens.
    // The previous bridge-only fixture could not catch main.css theme overrides.
    await page.setContent(`<style>${fs.readFileSync(new URL('css/main.css', root), 'utf8').replace(/^@import[^;]+;/m, '')}
    ${fs.readFileSync(new URL('css/heroui-bridge.css', root), 'utf8')}
    * { box-sizing: border-box; }
    body { padding: 24px; }
    .hero-nav { position: relative; display: flex; width: min(100%, 800px); }
    .hero-nav__btn { height: 48px; flex: 1; border: 0; padding: 0; }
    </style><body class="hero-body"><nav class="main-nav hero-nav"><button class="nav-btn hero-nav__btn active">Overview</button><button class="nav-btn hero-nav__btn">Practice</button></nav>
    <section class="hero-panel" id="browse-view">
      <div class="shui-segmented-control"><button class="shui-segmented-btn active">All</button><button class="shui-segmented-btn">Reading</button></div>
      <button class="btn btn-primary">Primary</button><button class="btn btn-secondary">Secondary</button>
      <button class="btn btn-warning">Warning</button><button class="btn btn-info">Info</button>
      <div class="exam-item"><h4>Practice</h4><button class="exam-item-action-btn btn">Start</button></div>
    </section><section class="hero-panel" id="more-view"><button class="tool-card">More tools</button></section>
    <section id="settings-view"><button class="btn" id="practice-settings-entry-btn">Settings</button></section>
    <div class="record-summary"><h4>Record summary</h4></div><div class="modal-footer"><button class="btn btn-primary">Export</button></div>
    <section class="suite-flow-dialog"><h3 class="modal-title">Session flow</h3><button class="suite-flow-option" aria-pressed="true">Simulation</button></section></body>`);
    await page.evaluate(() => {
        window.AppData = { ready: Promise.resolve(), preferences: { getConsent: async () => ({ hasSeenGplLicense: true }) } };
        window.__navGeometryReads = 0;
        const nav = document.querySelector('.hero-nav');
        const original = nav.getBoundingClientRect.bind(nav);
        nav.getBoundingClientRect = () => { window.__navGeometryReads++; return original(); };
        nav.addEventListener('click', event => {
            nav.querySelectorAll('button').forEach(button => button.classList.toggle('active', button === event.target));
        });
    });
    await page.addScriptTag({ content: fs.readFileSync(new URL('js/presentation/indexInteractions.js', root), 'utf8') });
    await page.waitForTimeout(100);
    assert.equal(await page.evaluate(() => window.__navGeometryReads), 0);
    assert.equal(await page.locator('.hero-nav__liquid-indicator').count(), 0);
    await page.locator('.hero-nav__btn').nth(1).focus();
    await page.keyboard.press('Enter');
    assert.equal(await page.locator('.hero-nav__btn').nth(1).getAttribute('class'), 'nav-btn hero-nav__btn active');
    await page.waitForTimeout(300);
    const selection = await page.evaluate(() => {
        const buttons = document.querySelectorAll('.hero-nav__btn');
        return { activeBackground: getComputedStyle(buttons[1]).backgroundColor,
            inactiveBackground: getComputedStyle(buttons[0]).backgroundColor,
            reads: window.__navGeometryReads };
    });
    assert.notEqual(selection.activeBackground, selection.inactiveBackground);
    assert.equal(selection.reads, 0, 'navigation selection requires no geometry measurements');
    await page.setViewportSize({ width: 480, height: 800 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await page.locator('.hero-nav__btn').nth(0).focus();
    await page.keyboard.press('Enter');
    assert.equal(await page.locator('.hero-nav__btn.active').textContent(), 'Overview');
    assert.equal(await page.locator('.hero-nav__btn.active').evaluate(node => getComputedStyle(node).transitionProperty), 'none');
    for (const theme of ['default', 'bloom-dark', 'ascii', 'retired-blue']) {
        await page.evaluate(theme => {
            document.documentElement.dataset.theme = theme === 'retired-blue' ? 'blue' : 'heroui';
            document.body.className = 'hero-body' + (theme === 'retired-blue' ? ' theme-blue blue-dark-mode' : '')
                + (theme === 'bloom-dark' ? ' bloom-dark-mode' : '');
            document.body.dataset.bgTheme = theme === 'ascii' ? 'ascii-flower' : '';
        }, theme);
        for (const width of [480, 1280]) {
            await page.setViewportSize({ width, height: 900 });
            await page.locator('.hero-nav__btn').nth(1).hover();
            const styles = await page.evaluate(() => {
                const active = document.querySelector('.hero-nav__btn.active');
                const inactive = document.querySelector('.hero-nav__btn:not(.active)');
                const selectors = '.hero-nav__btn, .shui-segmented-btn, .btn, .tool-card, .record-summary h4, .suite-flow-option';
                return {
                    active: getComputedStyle(active).backgroundColor,
                    inactive: getComputedStyle(inactive).backgroundColor,
                    navBefore: getComputedStyle(active, '::before').content,
                    gradients: [...document.querySelectorAll(selectors)].filter(node => getComputedStyle(node).backgroundImage !== 'none').map(node => node.className),
                    blurredCards: [...document.querySelectorAll('.exam-item, .exam-item-action-btn')].filter(node => getComputedStyle(node).backdropFilter !== 'none').map(node => node.className),
                    overflow: document.documentElement.scrollWidth > innerWidth,
                    text: getComputedStyle(active).color,
                    modalText: getComputedStyle(document.querySelector('.modal-title')).color,
                    bodyImage: getComputedStyle(document.body).backgroundImage,
                    bodyAnimation: getComputedStyle(document.body).animationName
                };
            });
            assert.notEqual(styles.active, styles.inactive, `${theme}/${width}: selected navigation stays distinct from hover`);
            assert.equal(styles.navBefore, 'none', `${theme}/${width}: no second navigation highlight`);
            assert.deepEqual(styles.gradients, [], `${theme}/${width}: no retired component gradients`);
            assert.deepEqual(styles.blurredCards, [], `${theme}/${width}: card blur stays disabled`);
            assert.equal(styles.overflow, false, `${theme}/${width}: no horizontal overflow`);
            const channels = styles.text.match(/\d+/g).map(Number);
            assert.ok(theme.endsWith('dark') || theme === 'ascii' ? channels.every(value => value > 200) : channels.every(value => value < 70),
                `${theme}/${width}: navigation text follows the surface tone`);
            assert.equal(styles.modalText, styles.text, `${theme}/${width}: modal and navigation share readable text tokens`);
            if (theme === 'retired-blue') {
                assert.equal(styles.bodyImage, 'none', 'stale coastal attributes cannot draw the old sea scene');
                assert.equal(styles.bodyAnimation, 'none', 'stale coastal attributes cannot start its animations');
            }
            if (width === 1280 || theme === 'default') {
                fs.mkdirSync(new URL('./reports/', import.meta.url), { recursive: true });
                await page.screenshot({ path: fileURLToPath(new URL(`./reports/glass-controls-${theme}-${width}.png`, import.meta.url)) });
            }
        }
    }
    await page.addScriptTag({ content: fs.readFileSync(new URL('js/presentation/emojiIconizer.js', root), 'utf8') });
    await page.evaluate(() => {
        const root = document.createElement('section');
        root.id = 'emoji-fixture';
        root.innerHTML = '<span>📚 Book</span><code>📚 Code</code><div contenteditable="true">📚 Editor</div><svg><text>📚 SVG</text></svg>';
        document.body.appendChild(root);
        root.querySelector('span').append(document.createTextNode(' 📊 Chart'));
    });
    await page.waitForFunction(() => document.querySelectorAll('#emoji-fixture .ui-emoji-icon').length === 2);
    assert.equal(await page.locator('#emoji-fixture code').textContent(), '📚 Code');
    assert.equal(await page.locator('#emoji-fixture [contenteditable]').textContent(), '📚 Editor');
    assert.equal(await page.locator('#emoji-fixture svg text').textContent(), '📚 SVG');
    console.log(JSON.stringify({ status: 'pass', keyboardSelection: selection, emojiIcons: 2 }));
} finally {
    await browser.close();
}
