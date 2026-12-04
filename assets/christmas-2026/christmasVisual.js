// Christmas 2026 visual plugin for IELTS Atlas.
// Tactile hand-drawn paper & risograph print style with the Woolly Sheep IP.
// See developer/doc/Christmas-Visual-Plugin.md for the lifecycle contract.
(function registerChristmasVisual(global) {
    'use strict';

    const visuals = global.AtlasSeasonalVisuals = global.AtlasSeasonalVisuals || {};
    // Preserve an existing test fixture if one was injected prior to script load.
    if (typeof visuals.christmas2026?.mount === 'function') return;

    const ASSET_ITEMS = Object.freeze([
        { key: 'bough-left', className: 'xmas26-art xmas26-art--bough-left', src: 'assets/christmas-2026/bough-top-left.webp' },
        { key: 'bough-right', className: 'xmas26-art xmas26-art--bough-right', src: 'assets/christmas-2026/bough-top-right.webp' },
        { key: 'tree-left', className: 'xmas26-art xmas26-art--tree-left', src: 'assets/christmas-2026/tree-sheep-left.webp' },
        { key: 'sheep-hero', className: 'xmas26-art xmas26-art--sheep-hero', src: 'assets/christmas-2026/sheep-hero.webp' },
        { key: 'sheep-badge', className: 'xmas26-art xmas26-art--sheep-badge', src: 'assets/christmas-2026/sheep-badge.webp' }
    ]);

    // Cozy storybook frame cadence (~20fps) matching hand-drawn paper print charm.
    const FRAME_INTERVAL_MS = 1000 / 20;
    const COMPACT_FRAME_INTERVAL_MS = 1000 / 12;
    const MAX_CANVAS_PIXELS = 1_500_000;
    const TWO_PI = Math.PI * 2;

    function createSeededRandom(seed) {
        let state = seed >>> 0;
        return function nextRandom() {
            state = (Math.imul(1664525, state) + 1013904223) >>> 0;
            return state / 4294967296;
        };
    }

    function createParticles(width, height, seed) {
        const rand = createSeededRandom(seed);
        const area = Math.max(1, width * height);
        const compact = width < 768;
        const flakeCount = Math.min(compact ? 26 : 62, Math.max(compact ? 14 : 30, Math.round(area / 30000)));
        const flakes = [];
        for (let i = 0; i < flakeCount; i += 1) {
            const depth = 0.4 + rand() * 0.6;
            const kindRoll = rand();
            flakes.push({
                x: rand() * width,
                y: rand() * height,
                radius: (kindRoll > 0.78 ? 3.8 : 1.7) + depth * 2.1,
                kind: kindRoll > 0.78 ? 'asterisk' : 'dot',
                vy: (10 + rand() * 16) * depth,
                vx: (rand() - 0.5) * 8 * depth,
                phase: rand() * TWO_PI,
                rot: rand() * TWO_PI,
                rotSpeed: (rand() - 0.5) * 0.6,
                swayAmp: (5 + rand() * 11) * depth,
                swayFreq: 0.45 + rand() * 0.65,
                alpha: 0.45 + depth * 0.45,
                tint: rand() > 0.78 ? '#F2D27A' : '#FAF3DE'
            });
        }

        const starCount = compact ? 8 : 18;
        const stars = [];
        for (let i = 0; i < starCount; i += 1) {
            stars.push({
                x: rand() * width,
                y: rand() * height * 0.78,
                size: 4.5 + rand() * 4.5,
                phase: rand() * TWO_PI,
                speed: 0.9 + rand() * 1.1,
                baseAlpha: 0.35 + rand() * 0.45,
                color: rand() > 0.42 ? '#FAF3DE' : '#EFC766'
            });
        }

        return { flakes, stars };
    }

    function drawHandAsterisk(ctx, x, y, radius, color, alpha, rotation) {
        if (alpha <= 0.02) return;
        ctx.save();
        ctx.translate(x, y);
        ctx.rotate(rotation || 0);
        ctx.globalAlpha = alpha;
        ctx.strokeStyle = color;
        ctx.lineCap = 'round';
        ctx.lineWidth = Math.max(1.2, radius * 0.24);
        ctx.beginPath();
        for (let i = 0; i < 4; i += 1) {
            const ang = i * (Math.PI / 4);
            const r = i % 2 === 0 ? radius : radius * 0.72;
            const dx = Math.cos(ang) * r;
            const dy = Math.sin(ang) * r;
            ctx.moveTo(-dx, -dy);
            ctx.lineTo(dx, dy);
        }
        ctx.stroke();
        ctx.restore();
    }

    function drawPaperGarland(ctx, width, elapsedSec) {
        if (width < 420) return;
        const span = Math.min(width, 1680);
        const offsetX = (width - span) * 0.5;
        const sag = width < 768 ? 32 : 56;
        const y0 = 14;
        const yMid = y0 + sag;

        ctx.save();
        // Hand-inked charcoal string (directly echoing the vintage Noel bell card)
        ctx.strokeStyle = 'rgba(26, 23, 21, 0.56)';
        ctx.lineWidth = 1.6;
        ctx.beginPath();
        ctx.moveTo(offsetX + span * 0.13, y0);
        ctx.quadraticCurveTo(offsetX + span * 0.5, yMid, offsetX + span * 0.87, y0);
        ctx.stroke();

        const starSteps = width < 768 ? 7 : 13;
        for (let i = 1; i < starSteps; i += 1) {
            const t = i / starSteps;
            const omt = 1 - t;
            const sx = omt * omt * (offsetX + span * 0.13)
                + 2 * omt * t * (offsetX + span * 0.5)
                + t * t * (offsetX + span * 0.87);
            const sy = omt * omt * y0 + 2 * omt * t * yMid + t * t * y0;
            // Gentle stepped storybook blink
            const wave = Math.sin(elapsedSec * 1.8 + i * 1.25);
            const alpha = wave > 0 ? 0.92 : 0.58;
            const radius = i % 2 === 0 ? 6.2 : 4.8;
            drawHandAsterisk(ctx, sx, sy, radius, i % 3 === 0 ? '#F2CE6D' : '#FAF4E0', alpha, i * 0.35);
        }
        ctx.restore();
    }

    function mount({ host, signal, reducedMotion }) {
        if (!host || !signal) {
            throw new Error('Christmas visual mount requires host and signal');
        }

        let disposed = false;
        let motionEnabled = false;
        let rafId = null;
        let resizeTimer = null;
        let width = Math.max(1, global.innerWidth || 1280);
        let height = Math.max(1, global.innerHeight || 800);
        let dpr = 0;
        let lastFrameAt = 0;
        let elapsedSec = 0;
        let particles = createParticles(width, height, 20261225);

        let stage = null;
        let canvas = null;
        let ctx = null;
        const imageCleanups = [];

        function stopLoop() {
            if (rafId !== null) {
                try { global.cancelAnimationFrame(rafId); } catch (_) { }
                rafId = null;
            }
        }

        function clearResizeTimer() {
            if (resizeTimer !== null) {
                try { global.clearTimeout(resizeTimer); } catch (_) { }
                resizeTimer = null;
            }
        }

        function updateMotionAttribute() {
            if (stage) {
                stage.setAttribute('data-motion', motionEnabled ? 'running' : 'paused');
            }
        }

        function resizeCanvas() {
            if (disposed || signal.aborted || !canvas || !ctx) return;
            const nextWidth = Math.max(1, global.innerWidth || 1280);
            const nextHeight = Math.max(1, global.innerHeight || 800);
            // Snow and garlands are decorative. Bound the backing store on large displays.
            const nextDpr = Math.min(global.devicePixelRatio || 1, nextWidth < 768 ? 1 : 1.5,
                Math.sqrt(MAX_CANVAS_PIXELS / (nextWidth * nextHeight)));
            const sizeChanged = nextWidth !== width || nextHeight !== height || nextDpr !== dpr;
            if (!sizeChanged) return;
            width = nextWidth;
            height = nextHeight;
            dpr = nextDpr;
            canvas.width = Math.max(1, Math.floor(width * dpr));
            canvas.height = Math.max(1, Math.floor(height * dpr));
            ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
            particles = createParticles(width, height, 20261225);
            renderFrame(0);
        }

        function renderFrame(dtSec) {
            if (disposed || signal.aborted || !ctx) return;
            ctx.clearRect(0, 0, width, height);

            drawPaperGarland(ctx, width, elapsedSec);

            // Hand-drawn vintage paper starbursts
            const stars = particles.stars;
            for (let i = 0; i < stars.length; i += 1) {
                const s = stars[i];
                const pulse = Math.sin(elapsedSec * s.speed + s.phase) > -0.15 ? 1 : 0.52;
                drawHandAsterisk(ctx, s.x, s.y, s.size, s.color, s.baseAlpha * pulse, s.phase);
            }

            // Cut-paper cream snowflakes & tiny ink stars (zero digital gradients)
            const flakes = particles.flakes;
            for (let i = 0; i < flakes.length; i += 1) {
                const f = flakes[i];
                if (dtSec > 0) {
                    f.y += f.vy * dtSec;
                    f.x += (f.vx + Math.sin(elapsedSec * f.swayFreq + f.phase) * f.swayAmp) * dtSec;
                    f.rot += f.rotSpeed * dtSec;
                    if (f.y > height + 14) {
                        f.y = -12;
                        f.x = ((f.x % width) + width) % width;
                    }
                    if (f.x < -16) f.x = width + 14;
                    else if (f.x > width + 16) f.x = -14;
                }
                if (f.kind === 'asterisk') {
                    drawHandAsterisk(ctx, f.x, f.y, f.radius * 1.25, f.tint, f.alpha, f.rot);
                } else {
                    ctx.beginPath();
                    ctx.arc(f.x, f.y, f.radius, 0, TWO_PI);
                    ctx.fillStyle = f.tint;
                    ctx.globalAlpha = f.alpha;
                    ctx.fill();
                }
            }
            ctx.globalAlpha = 1;
        }

        function tick(now) {
            rafId = null;
            if (disposed || signal.aborted || !motionEnabled) return;
            try {
                if (lastFrameAt === 0) {
                    lastFrameAt = now;
                }
                const deltaMs = now - lastFrameAt;
                const interval = width < 768 ? COMPACT_FRAME_INTERVAL_MS : FRAME_INTERVAL_MS;
                if (deltaMs >= interval) {
                    const dtSec = Math.min(0.12, deltaMs / 1000);
                    lastFrameAt = now;
                    elapsedSec += dtSec;
                    renderFrame(dtSec);
                }
                if (!disposed && !signal.aborted && motionEnabled) {
                    rafId = global.requestAnimationFrame(tick);
                }
            } catch (error) {
                console.warn('[ChristmasVisual] animation frame stopped:', error);
                motionEnabled = false;
                stopLoop();
                updateMotionAttribute();
            }
        }

        function handleResize() {
            if (disposed || signal.aborted) return;
            clearResizeTimer();
            resizeTimer = global.setTimeout(() => {
                resizeTimer = null;
                if (disposed || signal.aborted) return;
                try {
                    resizeCanvas();
                } catch (error) {
                    console.warn('[ChristmasVisual] resize failed:', error);
                    stopLoop();
                }
            }, 120);
        }

        function handleAbort() {
            motionEnabled = false;
            stopLoop();
            clearResizeTimer();
            updateMotionAttribute();
        }

        function cleanup() {
            if (disposed) return;
            disposed = true;
            motionEnabled = false;
            stopLoop();
            clearResizeTimer();
            try { signal.removeEventListener('abort', handleAbort); } catch (_) { }
            try { global.removeEventListener('resize', handleResize); } catch (_) { }
            while (imageCleanups.length) {
                const detach = imageCleanups.pop();
                try { detach(); } catch (_) { }
            }
            if (canvas) {
                try {
                    canvas.width = 0;
                    canvas.height = 0;
                } catch (_) { }
            }
            ctx = null;
            canvas = null;
            stage = null;
            try { host.replaceChildren(); } catch (_) { }
        }

        try {
            if (signal.aborted) {
                return {
                    setMotionEnabled() {},
                    destroy() { cleanup(); }
                };
            }

            stage = document.createElement('div');
            stage.className = 'xmas26-stage';
            stage.setAttribute('data-motion', 'paused');
            if (reducedMotion) {
                stage.setAttribute('data-reduced-motion', 'true');
            }

            const backdrop = document.createElement('div');
            backdrop.className = 'xmas26-backdrop';
            stage.appendChild(backdrop);

            canvas = document.createElement('canvas');
            canvas.className = 'xmas26-canvas';
            canvas.setAttribute('aria-hidden', 'true');
            ctx = typeof canvas.getContext === 'function' ? canvas.getContext('2d', { alpha: true }) : null;
            stage.appendChild(canvas);

            const ornamentsLayer = document.createElement('div');
            ornamentsLayer.className = 'xmas26-ornaments';
            for (let i = 0; i < ASSET_ITEMS.length; i += 1) {
                const item = ASSET_ITEMS[i];
                const img = document.createElement('img');
                img.className = item.className;
                img.alt = '';
                img.decoding = 'async';
                img.setAttribute('aria-hidden', 'true');
                img.setAttribute('draggable', 'false');
                try {
                    global.AppDiagnostics?.declareResource?.(img, { url: item.src, optional: true });
                } catch (_) { }

                const onLoad = () => {
                    if (disposed || signal.aborted) return;
                    img.classList.add('is-loaded');
                };
                const onError = () => {
                    if (disposed || signal.aborted) return;
                    img.hidden = true;
                    img.style.display = 'none';
                };
                img.addEventListener('load', onLoad, { once: true });
                img.addEventListener('error', onError, { once: true });
                imageCleanups.push(() => {
                    img.removeEventListener('load', onLoad);
                    img.removeEventListener('error', onError);
                });
                img.src = item.src;
                if (img.complete && img.naturalWidth > 0) {
                    img.classList.add('is-loaded');
                }
                ornamentsLayer.appendChild(img);
            }
            stage.appendChild(ornamentsLayer);

            host.replaceChildren(stage);
            resizeCanvas();

            signal.addEventListener('abort', handleAbort, { once: true });
            global.addEventListener('resize', handleResize, { passive: true });
        } catch (error) {
            cleanup();
            throw error;
        }

        return {
            setMotionEnabled(enabled) {
                if (disposed || signal.aborted) return;
                const nextEnabled = Boolean(enabled);
                if (nextEnabled === motionEnabled) {
                    if (nextEnabled && rafId === null) {
                        lastFrameAt = 0;
                        rafId = global.requestAnimationFrame(tick);
                    }
                    return;
                }
                motionEnabled = nextEnabled;
                updateMotionAttribute();
                stopLoop();
                if (motionEnabled) {
                    lastFrameAt = 0;
                    rafId = global.requestAnimationFrame(tick);
                } else {
                    renderFrame(0);
                }
            },
            destroy() {
                cleanup();
            }
        };
    }

    visuals.christmas2026 = Object.freeze({ mount });
})(typeof window !== 'undefined' ? window : this);
