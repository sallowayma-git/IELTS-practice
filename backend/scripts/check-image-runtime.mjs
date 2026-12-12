// Feed this checker to `docker run ... node --input-type=module` through stdin.
// It intentionally stays outside the released image.
import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';

const directories = {
    '/app': ['LICENSE', 'assets', 'backend', 'css', 'index.html', 'js', 'templates'],
    '/app/assets': ['data', 'generated', 'images', 'vendor', 'wordlists'],
    '/app/backend': ['migrations', 'node_modules', 'package.json', 'scripts', 'src'],
    '/app/backend/scripts': ['migrate.mjs'],
    '/app/templates': ['exam-placeholder.html']
};
for (const [directory, expected] of Object.entries(directories)) {
    assert.deepEqual((await fs.readdir(directory)).sort(), [...expected].sort(), directory);
}

let runtimeFileCount = 0;
async function inspect(directory) {
    for (const entry of await fs.readdir(directory, { withFileTypes: true })) {
        const filename = path.join(directory, entry.name);
        if (filename === '/app/backend/node_modules') continue;
        assert.ok(!entry.isSymbolicLink(), `Unexpected application symlink: ${filename}`);
        assert.ok(!/^\.env(?:\.|$)|\.(?:md|py|dump|tar|gz|zip)$/i.test(entry.name),
            `Non-runtime application file: ${filename}`);
        if (entry.isDirectory()) await inspect(filename);
        else runtimeFileCount += 1;
    }
}
await inspect('/app');
for (const filename of [
    '/app/backend/node_modules/express/package.json',
    '/app/backend/src/server.js', '/app/backend/migrations/001_init.sql',
    '/app/js/bundles/core-foundation.bundle.js',
    '/app/assets/generated/reading-exams/manifest.js',
    '/app/assets/generated/reading-exams/reading-practice-unified.html',
    '/app/assets/generated/listening-exams/listening-practice-unified.html',
    '/app/assets/wordlists/ECDICT_LICENSE.txt'
]) await fs.access(filename);
assert.notEqual(process.getuid(), 0, 'The runtime image must not run as root');
console.log(JSON.stringify({ status: 'pass', runtimeFileCount, runtimeUser: process.getuid() }));
