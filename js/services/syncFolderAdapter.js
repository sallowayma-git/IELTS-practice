/* Local directory transport. OneDrive itself transports these files between computers. */
(function installSyncFolderAdapter(global) {
    'use strict';
    const model = global.FolderSyncModel;
    const DB = 'IELTSAtlasExternalBackupV2', STORE = 'binding', KEY = 'onedrive-static-sync-binding-v1';
    const MAX_BYTES = 32 * 1024 * 1024;
    const REVIEW_CACHE_MS = 30000;
    const REVIEW_RECHECK_LIMIT = 32;
    const cache = new Map();
    const fileSignature = file => file.lastModified + ':' + file.size;
    const remember = (path, signature) => cache.set(path, { signature, readAt: Date.now() });
    function supported() { return global.isSecureContext !== false && typeof global.showDirectoryPicker === 'function' && !!global.navigator?.locks; }
    function pick() {
        if (!supported()) throw new Error('请使用桌面 Chrome / Edge；若直接打开文件不支持，请通过固定 localhost 地址打开');
        // Invoke before awaiting anything: directory selection needs the original click activation.
        return global.showDirectoryPicker({ id: 'ielts-atlas-onedrive-sync', mode: 'readwrite', startIn: 'documents' });
    }
    async function binding(value) {
        const db = await new Promise((resolve, reject) => {
            const request = global.indexedDB.open(DB, 1);
            request.onupgradeneeded = () => { if (!request.result.objectStoreNames.contains(STORE)) request.result.createObjectStore(STORE); };
            request.onsuccess = () => resolve(request.result);
            request.onerror = () => reject(request.error);
        });
        try {
            return await new Promise((resolve, reject) => {
                const write = value !== undefined;
                const tx = db.transaction(STORE, write ? 'readwrite' : 'readonly');
                const store = tx.objectStore(STORE);
                const request = write ? (value === null ? store.delete(KEY) : store.put(value, KEY)) : store.get(KEY);
                tx.oncomplete = () => resolve(write ? value : request.result || null);
                tx.onerror = tx.onabort = () => reject(tx.error || new Error('同步文件夹绑定保存失败'));
            });
        } finally { db.close(); }
    }
    async function resetBarrier(active) {
        const db = await new Promise((resolve, reject) => {
            const request = global.indexedDB.open('IELTSAtlasDataV2');
            let absent = false;
            request.onupgradeneeded = () => { absent = true; request.transaction.abort(); };
            request.onerror = () => absent ? resolve(null) : reject(request.error);
            request.onsuccess = () => resolve(request.result);
        });
        if (!db) return { enabled: false, pending: 0 };
        try {
            if (!db.objectStoreNames.contains('system')) return { enabled: false, pending: 0 };
            return await new Promise((resolve, reject) => {
                const tx = db.transaction('system', 'readwrite');
                const store = tx.objectStore('system');
                const request = store.get(model.STATE_KEY);
                if (active) {
                    request.onsuccess = () => {
                        if (request.result?.envelope?.data?.enabled || request.result?.envelope?.data?.pending?.length) {
                            store.put({ logicalKey: model.RESET_KEY, active: true });
                        }
                    };
                } else store.delete(model.RESET_KEY);
                tx.oncomplete = () => {
                    const state = request.result?.envelope?.data;
                    try {
                        if (active && request.result) model.assertState(state);
                        resolve(active && state ? model.status(state) : { enabled: false, pending: 0 });
                    }
                    catch (error) { reject(error); }
                };
                tx.onabort = tx.onerror = () => reject(tx.error || new Error('无法建立数据清理屏障'));
            });
        } finally { db.close(); }
    }
    function requestPermission(handle) {
        if (!handle?.requestPermission) return Promise.resolve('denied');
        return handle.requestPermission({ mode: 'readwrite' });
    }
    async function permission(handle) {
        if (!handle?.queryPermission) return 'denied';
        return handle.queryPermission({ mode: 'readwrite' });
    }
    async function parseFile(file) {
        if (!file.size || file.size > MAX_BYTES) throw new Error('同步文件为空或超过 32 MB，请保留文件并检查');
        const text = await file.text();
        let value;
        try { value = JSON.parse(text); } catch (_) { throw new Error('同步文件尚未完整下载或 JSON 损坏，将自动重试'); }
        model.safeJson(value);
        return value;
    }
    async function readJson(dir, name) {
        const handle = await dir.getFileHandle(name, { create: false });
        return parseFile(await handle.getFile());
    }
    async function readOperationFile(file) {
        const envelope = await parseFile(file);
        if (envelope.format !== model.FORMAT + '-file' || envelope.version !== envelope.operation?.version) {
            throw new Error('同步日志格式不兼容，请更新两台电脑上的项目');
        }
        model.validateOperation(envelope.operation);
        if (envelope.sha256 !== model.digest(envelope.operation)) throw new Error('同步日志摘要校验失败');
        return envelope;
    }
    async function writeJson(dir, name, value, expectedHash) {
        const text = JSON.stringify(value);
        if (new TextEncoder().encode(text).length > MAX_BYTES) throw new Error('单条同步操作超过 32 MB，已保留待发送队列');
        const marker = name === 'workspace.json';
        if (marker) {
            try {
                await dir.getFileHandle(name);
                throw new Error('同步空间已出现，请重新连接；不会覆盖原有空间');
            } catch (error) { if (error.name !== 'NotFoundError') throw error; }
        }
        const file = await dir.getFileHandle(name, { create: true });
        const writer = await file.createWritable({ mode: 'exclusive' });
        try {
            if (marker && (await file.getFile()).size) throw new Error('同步空间已出现，请重新连接；不会覆盖原有空间');
            if (expectedHash !== undefined) {
                const current = await file.getFile();
                const actual = current.size ? (await readOperationFile(current)).sha256 : null;
                if (actual !== expectedHash) throw new Error('同步文件已变化，稍后会重试');
            }
            await writer.write(text); await writer.close();
        }
        catch (error) { try { await writer.abort(); } catch (_) { /* already closed */ } throw error; }
        const storedFile = await file.getFile();
        const stored = await parseFile(storedFile);
        if (!model.equal(stored, value)) throw new Error('同步文件回读校验失败，稍后会重试');
        return fileSignature(storedFile);
    }
    function assertWorkspace(value, expected) {
        if (!value || value.format !== model.FORMAT || value.version !== model.VERSION || !model.identifier(value.spaceId)) {
            throw new Error('空间标记不完整或格式不兼容，请等待下载并确认所有电脑使用同版本静态版。原有空间会保留。');
        }
        if (expected && value.spaceId !== expected) throw new Error('文件夹的数据空间标识已改变，请重新连接；本机记录仍然保留');
        return value;
    }
    async function openWorkspace(selected, confirmCreate = () => false) {
        const found = async dir => {
            try { return assertWorkspace(await readJson(dir, 'workspace.json')); }
            catch (error) { if (error.name !== 'NotFoundError') throw error; return null; }
        };
        const direct = await found(selected);
        if (direct) return { directory: selected, spaceId: direct.spaceId, name: selected.name, existing: true };
        let child;
        try { child = await selected.getDirectoryHandle('user-data'); }
        catch (error) { if (error.name !== 'NotFoundError') throw error; }
        if (child) {
            const existing = await found(child);
            if (existing) return { directory: child, spaceId: existing.spaceId, name: child.name, existing: true };
            throw new Error('未找到 user-data 的空间标记。已有空间请等待 OneDrive 下载完成，首次使用请直接选择空的专用目录。');
        }
        async function requireEmpty() {
            for await (const entry of selected.values()) {
                throw new Error('文件夹已有内容或尚未完整下载。请直接选择空的专用目录，或等待已有空间下载完成。');
            }
        }
        await requireEmpty();
        if (typeof confirmCreate !== 'function' || !await confirmCreate()) throw new Error('已取消初始化，本机学习记录仍保留');
        // OneDrive may have downloaded the existing marker while confirmation was open.
        const late = await found(selected);
        if (late) return { directory: selected, spaceId: late.spaceId, name: selected.name, existing: true };
        await requireEmpty();
        const workspace = { format: model.FORMAT, version: model.VERSION, spaceId: model.uuid(), createdAt: new Date().toISOString() };
        await writeJson(selected, 'workspace.json', workspace);
        return { directory: selected, spaceId: workspace.spaceId, name: selected.name, existing: false };
    }
    async function workspace(binding) {
        assertWorkspace(await readJson(binding.directory, 'workspace.json'), binding.spaceId);
        const version = await binding.directory.getDirectoryHandle('sync-v1', { create: true });
        const space = await version.getDirectoryHandle(binding.spaceId, { create: true });
        return space.getDirectoryHandle('ops', { create: true });
    }
    async function assertBackupDestination(directory) {
        const saved = await binding();
        const withinSync = saved?.directory && await saved.directory.resolve(directory) !== null;
        const marker = await readJson(directory, 'workspace.json').catch(() => null);
        if (withinSync || marker?.format === model.FORMAT) {
            throw new Error('请为本地磁盘备份选择另一个文件夹，避免将整份备份写进 OneDrive 同步空间');
        }
    }
    async function publishReview(folder, envelope, change) {
        const operation = envelope.operation;
        const stem = 'review-' + model.digest(change.key);
        // Each slot remains a normal operation file. Replacing one file avoids
        // depending on the cloud to deliver a new file before a deletion.
        for (let slot = 0; ; slot++) {
            const name = stem + (slot ? '-' + slot : '') + '.json';
            const path = operation.writerId + '/' + name;
            let existing;
            try { existing = await folder.getFileHandle(name, { create: false }); }
            catch (error) { if (error.name !== 'NotFoundError') throw error; }
            if (!existing) {
                remember(path, await writeJson(folder, name, envelope, null));
                return;
            }
            const file = await existing.getFile();
            let previous;
            try { previous = await readOperationFile(file); }
            catch (_) { continue; } // Leave incomplete or damaged files intact.
            if (previous.operation.id === operation.id) {
                if (!model.equal(previous, envelope)) throw new Error('同一复习日志 ID 对应不同内容，已保留队列');
                remember(path, fileSignature(file));
                return;
            }
            if (model.supersedesReview(previous.operation, operation)) return;
            if (model.supersedesReview(operation, previous.operation)) {
                remember(path, await writeJson(folder, name, envelope, previous.sha256));
                return;
            }
            // Keep genuinely concurrent branches in separate files.
        }
    }
    async function publish(root, operation) {
        model.validateOperation(operation);
        const folder = await root.getDirectoryHandle(operation.writerId, { create: true });
        const name = operation.id + '.json';
        const path = operation.writerId + '/' + name;
        const envelope = { format: model.FORMAT + '-file', version: operation.version, sha256: model.digest(operation), operation };
        const review = model.reviewChange(operation);
        if (review) return publishReview(folder, envelope, review);
        let previous = null;
        try { previous = await folder.getFileHandle(name, { create: false }); }
        catch (error) { if (error.name !== 'NotFoundError') throw error; }
        if (previous) {
            const file = await previous.getFile();
            let existing = null;
            try { existing = await parseFile(file); } catch (_) { /* an interrupted own write can be recovered */ }
            if (existing && model.equal(existing, envelope)) {
                remember(path, fileSignature(file));
                return;
            }
            if (existing?.format === model.FORMAT + '-file' && existing.sha256 === model.digest(existing.operation)) {
                throw new Error('日志文件名已存在但内容不同，已保留队列：' + name);
            }
            // Only an own pending filename is repaired, preserving the incomplete bytes for recovery.
            const recovery = await folder.getFileHandle(name + '.incomplete-' + model.uuid() + '.txt', { create: true });
            const writer = await recovery.createWritable();
            try { await writer.write(await file.text()); await writer.close(); }
            catch (error) { try { await writer.abort(); } catch (_) { } throw error; }
        }
        remember(path, await writeJson(folder, name, envelope));
    }
    async function scan(root, visit) {
        const errors = [];
        const rechecks = [];
        let files = 0;
        const read = async (path, file, signature) => {
            const envelope = await readOperationFile(file);
            await visit(envelope.operation, envelope.sha256);
            remember(path, signature); files++;
        };
        for await (const writer of root.values()) {
            if (writer.kind !== 'directory') continue;
            for await (const handle of writer.values()) {
                if (handle.kind !== 'file' || !/\.json$/i.test(handle.name)) continue;
                const path = writer.name + '/' + handle.name;
                try {
                    const file = await handle.getFile();
                    const signature = fileSignature(file);
                    const cached = cache.get(path);
                    if (cached?.signature === signature) {
                        if (handle.name.startsWith('review-') && Date.now() - cached.readAt >= REVIEW_CACHE_MS) {
                            rechecks.push({ path, file, signature, readAt: cached.readAt });
                        }
                        continue;
                    }
                    await read(path, file, signature);
                } catch (error) { errors.push({ path, message: error.message }); }
            }
        }
        // File timestamps can be coarse. Recheck old signatures gradually so
        // an unchanged large vocabulary does not force a full reread at once.
        rechecks.sort((left, right) => left.readAt - right.readAt);
        for (const { path, file, signature } of rechecks.slice(0, REVIEW_RECHECK_LIMIT)) {
            try { await read(path, file, signature); }
            catch (error) {
                remember(path, signature); // Rotate failed rechecks too.
                errors.push({ path, message: error.message });
            }
        }
        return { files, errors };
    }
    global.SyncFolderAdapter = Object.freeze({ supported, pick, binding, permission, requestPermission,
        openWorkspace, workspace, assertBackupDestination, publish, scan, resetBarrier, clearCache() { cache.clear(); } });
})(typeof window !== 'undefined' ? window : globalThis);
