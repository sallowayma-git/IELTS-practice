/**
 * Markdown 导出器
 * 用于将练习数据导出为 Markdown 格式
 */
class MarkdownExporter {
    normalizeTitle(rawTitle) {
        if (!rawTitle) return '未知题目';
        const title = String(rawTitle).trim();
        if (!title) return '未知题目';

        // 兼容类似 "IELTS Listening Practice - Part 4 Leatherback Turtles" 的标题
        const practiceMatch = title.match(/ielts\s+listening\s+practice\s*-\s*part\s*\d+\s*[:\-]?\s*(.+)$/i);
        if (practiceMatch && practiceMatch[1]) {
            return practiceMatch[1].trim();
        }

        // 通用的 “A - B” 结构，优先取末尾部分
        if (title.includes(' - ')) {
            const segments = title.split(' - ').map(s => s.trim()).filter(Boolean);
            if (segments.length > 1) {
                return segments[segments.length - 1];
            }
        }

        return title;
    }

    hasAnswerDetails(record) {
        if (!record) return false;
        return [record.answerComparison, record.realData?.answerComparison,
            record.answers, record.realData?.answers, record.scoreInfo?.details,
            record.realData?.scoreInfo?.details, record.answerDetails, record.realData?.answerDetails]
            .some(value => value && typeof value === 'object' && Object.keys(value).length > 0);
    }

    isAnswerMap(value) {
        return Object.prototype.toString.call(value) === '[object Object]';
    }

    // 合并 comparison 与其他来源以补全缺失 correctAnswer
    mergeComparisonWithCorrections(record) {
        const comparison = JSON.parse(JSON.stringify(record.answerComparison || {}));
        const sources = [this.getCorrectAnswers(record)].filter(source => this.isAnswerMap(source));
        const getFromSources = (key) => {
            for (const src of sources) {
                if (src && src[key] != null && String(src[key]).trim() !== '') return src[key];
            }
            return null;
        };
        Object.keys(comparison).forEach(key => {
            const item = comparison[key] || {};
            if (item.correctAnswer == null || String(item.correctAnswer).trim() === '') {
                const fixed = getFromSources(key);
                if (fixed != null) item.correctAnswer = fixed;
            }
            if (item.userAnswer == null) item.userAnswer = '';
            if (item.correctAnswer == null) item.correctAnswer = '';
            comparison[key] = item;
        });
        // 映射 qa.. 到可能对应的数值区间 q14..q20
        const letterKeys = Object.keys(comparison).filter(k => /^q[a-z]$/i.test(k));
        if (letterKeys.length > 0) {
            let numericKeys = Object.keys(comparison).filter(k => /q\d+$/i.test(k));
            if (numericKeys.length === 0) {
                for (const src of sources) {
                    if (!src) continue;
                    numericKeys.push(...Object.keys(src).filter(k => /q\d+$/i.test(k)));
                }
                numericKeys = Array.from(new Set(numericKeys));
            }
            letterKeys.sort();
            numericKeys.sort((a,b) => (parseInt(a.replace(/\D/g,''))||0) - (parseInt(b.replace(/\D/g,''))||0));
            if (numericKeys.length >= letterKeys.length) {
                let bestStart = 0, found = false;
                for (let i=0; i+letterKeys.length-1 < numericKeys.length; i++) {
                    const first = parseInt(numericKeys[i].replace(/\D/g,''));
                    const last = parseInt(numericKeys[i+letterKeys.length-1].replace(/\D/g,''));
                    if (!isNaN(first) && !isNaN(last) && (last - first + 1) === letterKeys.length) { bestStart = i; found = true; break; }
                }
                const slice = numericKeys.slice(found ? bestStart : 0, (found ? bestStart : 0) + letterKeys.length);
                for (let i=0; i<letterKeys.length; i++) {
                    const lk = letterKeys[i], nk = slice[i];
                    if (!nk) continue;
                    const item = comparison[lk] || {};
                    if (!item.correctAnswer || String(item.correctAnswer).trim() === '') {
                        const nkItem = comparison[nk];
                        let val = nkItem && nkItem.correctAnswer;
                        if (!val) val = getFromSources(nk);
                        if (val != null) item.correctAnswer = val;
                    }
                    if (item.userAnswer == null) item.userAnswer = '';
                    if (item.correctAnswer == null) item.correctAnswer = '';
                    comparison[lk] = item;
                }
            }
        }
        return comparison;
    }
    async getPracticeRecordsUnified() {
        if (!window.AppData || !window.AppData.practice) throw new Error('AppData.practice is unavailable');
        await window.AppData.ready;
        const records = await window.AppData.practice.list({ projection: 'full' });
        return Array.isArray(records) ? records : [];
    }

    /**
     * 导出所有练习记录为 Markdown 格式
     */
    exportToMarkdown() {
        return new Promise((resolve, reject) => {
            try {
                console.log('[MarkdownExporter] 开始导出过程');
                
                // 显示进度指示器
                this.showProgressIndicator();
                
                // 设置超时机制
                const timeout = setTimeout(() => {
                    this.hideProgressIndicator();
                    reject(new Error('导出超时，请尝试减少数据量'));
                }, 30000); // 30秒超时
                
                // 使用setTimeout避免阻塞UI
                setTimeout(() => {
                    try {
                        this.performExport()
                            .then(result => {
                                clearTimeout(timeout);
                                resolve(result);
                            })
                            .catch(error => {
                                clearTimeout(timeout);
                                this.hideProgressIndicator();
                                reject(error);
                            });
                    } catch (error) {
                        clearTimeout(timeout);
                        this.hideProgressIndicator();
                        reject(error);
                    }
                }, 100);
                
            } catch (error) {
                console.error('Markdown导出失败:', error);
                this.hideProgressIndicator();
                reject(error);
            }
        });
    }

    /**
     * 执行实际的导出操作
     */
    async performExport() {
        try {
            let practiceRecords = [];
            
            this.updateProgress('正在加载数据...');
            
            // 让出控制权
            await new Promise(resolve => setTimeout(resolve, 10));
            
            // 只使用统一 practice domain 数据
            practiceRecords = await this.getPracticeRecordsUnified();
            
            if (practiceRecords.length === 0) {
                throw new Error('没有练习记录可导出');
            }

            console.log(`[MarkdownExporter] 找到 ${practiceRecords.length} 条记录`);
            
            // 限制记录数量避免卡死
            // 不再强制截断，保留全部记录（当前数据量约160条）

            this.updateProgress('正在处理数据...');
            await new Promise(resolve => setTimeout(resolve, 10));
            
            // 使用数据一致性管理器确保数据质量
            if (window.DataConsistencyManager) {
                const manager = new DataConsistencyManager();
                
                // 生成数据质量报告
                const qualityReport = manager.getDataQualityReport(practiceRecords);
                console.log('[MarkdownExporter] 数据质量报告:', qualityReport);
                
                // 修复数据不一致问题
                practiceRecords = await this.processRecordsInBatches(practiceRecords, manager);
                console.log('[MarkdownExporter] 数据一致性修复完成');
                
                // 验证修复结果
                const postFixReport = manager.getDataQualityReport(practiceRecords);
                console.log('[MarkdownExporter] 修复后质量报告:', postFixReport);
            }

            this.updateProgress('正在生成内容...');
            await new Promise(resolve => setTimeout(resolve, 10));
            
            // 按日期分组记录
            const recordsByDate = await this.groupRecordsByDateAsync(practiceRecords);
            
            // 生成 Markdown 内容
            const markdownContent = await this.generateMarkdownContentAsync(recordsByDate);
            
            this.updateProgress('正在下载文件...');
            await new Promise(resolve => setTimeout(resolve, 10));
            
            // 下载文件
            this.downloadMarkdownFile(markdownContent);
            
            this.hideProgressIndicator();
            
            return markdownContent;
            
        } catch (error) {
            console.error('Markdown导出失败:', error);
            this.hideProgressIndicator();
            throw error;
        }
    }

    /**
     * 批量处理记录以避免阻塞
     */
    async processRecordsInBatches(practiceRecords, manager) {
        const batchSize = 10;
        const processedRecords = [];
        
        for (let i = 0; i < practiceRecords.length; i += batchSize) {
            const batch = practiceRecords.slice(i, i + batchSize);
            
            for (let j = 0; j < batch.length; j++) {
                const record = batch[j];
                try {
                    const processed = manager.ensureConsistency ? manager.ensureConsistency(record) : record;
                    processedRecords.push(processed);
                } catch (error) {
                    console.warn('[MarkdownExporter] 处理记录失败:', error);
                    processedRecords.push(record); // 使用原始记录
                }
            }
            
            // 每处理一批就让出控制权
            if (i + batchSize < practiceRecords.length) {
                await new Promise(resolve => setTimeout(resolve, 10));
                this.updateProgress(`正在处理数据... (${Math.min(i + batchSize, practiceRecords.length)}/${practiceRecords.length})`);
            }
        }
        
        return processedRecords;
    }

    /**
     * 异步按日期分组记录
     */
    async resolveExamForRecord(record) {
        if (typeof window.resolveExamForPracticeRecord !== 'function') {
            return null;
        }
        return window.resolveExamForPracticeRecord(record);
    }

    enhanceRecordForExport(record, exam = null) {
        const metadata = record && record.metadata && typeof record.metadata === 'object'
            ? record.metadata
            : {};
        return {
            ...record,
            examInfo: exam || {},
            title: record.title || metadata.examTitle || exam?.title || '未知题目',
            category: record.category || metadata.category || exam?.category || 'Unknown',
            frequency: record.frequency || metadata.frequency || exam?.frequency || 'unknown'
        };
    }

    async groupRecordsByDateAsync(practiceRecords) {
        const grouped = {};
        
        for (let i = 0; i < practiceRecords.length; i++) {
            const record = practiceRecords[i];
            
            // 获取日期字符串 (YYYY-MM-DD)
            const date = new Date(record.startTime || record.date).toISOString().split('T')[0];
            
            if (!grouped[date]) {
                grouped[date] = [];
            }
            
            const exam = await this.resolveExamForRecord(record);
            const enhancedRecord = this.enhanceRecordForExport(record, exam);
            
            grouped[date].push(enhancedRecord);
            
            // 每处理20条记录就让出控制权
            if (i % 20 === 19) {
                await new Promise(resolve => setTimeout(resolve, 5));
            }
        }
        
        return grouped;
    }

    /**
     * 按日期分组记录（同步版本，保持兼容性）
     */
    groupRecordsByDate(practiceRecords) {
        const grouped = {};
        
        practiceRecords.forEach(record => {
            // 获取日期字符串 (YYYY-MM-DD)
            const date = new Date(record.startTime || record.date).toISOString().split('T')[0];
            
            if (!grouped[date]) {
                grouped[date] = [];
            }
            
            const enhancedRecord = this.enhanceRecordForExport(record);
            
            grouped[date].push(enhancedRecord);
        });
        
        return grouped;
    }

    /**
     * 异步生成 Markdown 内容
     */
    async generateMarkdownContentAsync(recordsByDate) {
        let markdown = '# 练习记录导出\n\n';
        markdown += `导出时间: ${new Date().toLocaleString()}\n\n`;
        
        // 按日期排序（最新的在前）
        const sortedDates = Object.keys(recordsByDate).sort((a, b) => b.localeCompare(a));
        
        // 处理全部日期（当前数据量可承受）
        const datesToProcess = sortedDates;
        
        for (let i = 0; i < datesToProcess.length; i++) {
            const date = datesToProcess[i];
            const records = recordsByDate[date];
            
            // 更新进度
            this.updateProgress(`正在处理 ${date} 的记录... (${i + 1}/${datesToProcess.length})`);
            
            // 添加日期标题
            markdown += `## ${date}\n\n`;
            
            // 处理当天全部记录
            const recordsToProcess = records;
            
            for (let j = 0; j < recordsToProcess.length; j++) {
                const record = recordsToProcess[j];
                try {
                    const recordMarkdown = this.generateRecordMarkdown(record);
                    markdown += recordMarkdown;
                    markdown += '\n\n'; // 记录之间空两行
                } catch (error) {
                    console.warn('[MarkdownExporter] 生成记录Markdown失败:', error);
                    markdown += `### 记录处理失败: ${record.id || 'unknown'}\n\n`;
                }
                
                // 每处理5条记录就让出控制权
                if (j % 5 === 4) {
                    await new Promise(resolve => setTimeout(resolve, 5));
                }
            }
            
            // 每处理完一个日期就让出控制权
            await new Promise(resolve => setTimeout(resolve, 10));
        }
        
        return markdown;
    }

    /**
     * 生成 Markdown 内容（同步版本，保持兼容性）
     */
    generateMarkdownContent(recordsByDate) {
        let markdown = '# 练习记录导出\n\n';
        markdown += `导出时间: ${new Date().toLocaleString()}\n\n`;
        
        // 按日期排序（最新的在前）
        const sortedDates = Object.keys(recordsByDate).sort((a, b) => b.localeCompare(a));
        
        for (let i = 0; i < sortedDates.length; i++) {
            const date = sortedDates[i];
            const records = recordsByDate[date];
            
            // 添加日期标题
            markdown += `## ${date}\n\n`;
            
            for (let j = 0; j < records.length; j++) {
                const record = records[j];
                markdown += this.generateRecordMarkdown(record);
                markdown += '\n\n'; // 记录之间空两行
            }
        }
        
        return markdown;
    }

    /**
     * 生成单个记录的 Markdown
     */
    generateRecordMarkdown(record, level = 3, passageLabel = '') {
        record = this.prepareExportRecord(record);
        const { title, category, frequency } = record;
        const metadata = record.metadata || {};
        const displayTitle = this.normalizeTitle(
            metadata.examTitle
            || metadata.title
            || title
            || record.examId
            || '未知题目'
        );
        const categoryLabel = metadata.category || category || 'Unknown';
        const frequencyLabel = metadata.frequency || frequency || 'unknown';
        const metrics = this.resolveScoreMetrics(record);
        
        // 标题行
        const heading = passageLabel
            ? `${passageLabel}: ${metadata.examTitle || metadata.title || title || record.examTitle || record.examId || record.suiteId || '未知题目'}`
            : `${categoryLabel}-${frequencyLabel}-${displayTitle}`;
        let markdown = `${'#'.repeat(Math.min(level, 6))} ${this.escapeMarkdownText(heading)} ${metrics.correct}/${metrics.total} (${metrics.percentage}${metrics.percentage === '未知' ? '' : '%'})\n\n`;
        markdown += `**用时:** ${this.formatDuration(this.resolveDuration(record))}\n\n`;

        const passages = this.getExportPassages(record);
        if (passages.length) {
            passages.forEach((passage, index) => {
                markdown += this.generateRecordMarkdown(passage, level + 1, `第${index + 1}篇`) + '\n';
            });
            // Old suites may retain answers only in the root aggregate. Keep
            // uncovered scoped rows, but do not repeat copies of child answers.
            const covered = new Map();
            const collect = (passage, parentScope = '') => {
                for (const row of window.AnswerComparisonUtils.getNormalizedEntries(passage)) {
                    const questionKey = row.canonicalKey.split('::').pop();
                    for (const key of [row.sourceEntryKey, passage.sessionId, passage.id, passage.examId, passage.suiteId, passage.metadata?.examId]) {
                        if (key == null) continue;
                        for (const scope of [String(key), parentScope ? `${parentScope}::${key}` : String(key)]) {
                            if (!covered.has(scope)) covered.set(scope, new Set());
                            covered.get(scope).add(questionKey);
                        }
                    }
                }
                const identity = passage.sessionId || passage.id || passage.examId || passage.metadata?.examId;
                const scope = identity ? [parentScope, identity].filter(Boolean).join('::') : parentScope;
                this.getExportPassages(passage).forEach(child => collect(child, scope));
            };
            passages.forEach(passage => collect(passage));
            const remaining = window.AnswerComparisonUtils.getNormalizedEntries(record)
                .filter(entry => !entry.sourceEntryKey
                    || !covered.get(entry.sourceEntryKey)?.has(entry.canonicalKey.split('::').pop()));
            if (remaining.length) {
                markdown += `${'#'.repeat(Math.min(level + 1, 6))} 历史聚合答案明细\n\n`;
                markdown += this.generateScopedTables(remaining, level + 2);
            }
            return markdown;
        }
        
        // 如果有详细答题数据，生成表格
        if (this.hasAnswerDetails(record)) {
            markdown += this.generateAnswerTable(record.realData || {}, record);
        } else {
            // 如果没有详细数据，显示基本信息
            markdown += `**分数:** ${metrics.correct}/${metrics.total}\n`;
            markdown += `**准确率:** ${metrics.percentage}${metrics.percentage === '未知' ? '' : '%'}\n`;
            markdown += '\n未保存逐题答案明细。\n';
        }
        
        return markdown;
    }

    // Export-only views: never migrate, persist, or rewrite the saved record.
    prepareExportRecord(record) {
        const source = record || {};
        const rawData = this.isAnswerMap(source.rawData) ? source.rawData : {};
        const realData = {
            ...(this.isAnswerMap(rawData.realData) ? rawData.realData : {}),
            ...rawData,
            ...(this.isAnswerMap(source.realData) ? source.realData : {})
        };
        const passages = source.suiteEntries || realData.suiteEntries || source.metadata?.suiteEntries;
        return { ...source, realData, answerDetails: source.answerDetails || realData.answerDetails,
            suiteEntries: Array.isArray(passages)
                ? passages.filter(entry => entry && typeof entry === 'object' && !Array.isArray(entry))
                    .map(entry => this.prepareExportRecord(entry)) : undefined };
    }

    getExportPassages(record) {
        const seen = new Set();
        return (Array.isArray(record.suiteEntries) ? record.suiteEntries : [])
            .filter(entry => entry && typeof entry === 'object' && !Array.isArray(entry))
            .map(entry => this.prepareExportRecord(entry))
            .filter((entry, index) => {
                const identity = entry.sessionId || entry.id || entry.examId || entry.metadata?.examId || `suite-entry-${index}`;
                if (seen.has(identity)) return false;
                seen.add(identity);
                return true;
            });
    }

    resolveDuration(record) {
        const rd = record.realData || {};
        const raw = record.rawData || {};
        const score = record.scoreInfo || rd.scoreInfo || {};
        const values = [record.duration, rd.duration, record.durationSeconds, record.duration_seconds,
            record.elapsedSeconds, record.elapsed_seconds, record.timeSpent, record.time_spent,
            rd.durationSeconds, rd.elapsedSeconds, rd.timeSpent, score.duration, score.timeSpent,
            raw.duration, raw.durationSeconds, raw.elapsedSeconds, raw.timeSpent];
        let saved = null;
        for (const value of values) {
            if ((typeof value === 'number' || (typeof value === 'string' && value.trim()))
                && Number.isFinite(Number(value)) && Number(value) >= 0) {
                saved = Number(value);
                break;
            }
        }
        if (saved > 0) return { seconds: saved, source: 'record' };
        const passages = this.getExportPassages(record);
        const durations = passages.map(passage => this.resolveDuration(passage));
        if (passages.length && durations.every(value => value !== null)) {
            const seconds = durations.reduce((sum, value) => sum + value.seconds, 0);
            // AppData's summary defaults missing root duration to zero. Its full
            // projection cannot distinguish that default from an explicit zero.
            // Label a complete child sum as derived, never as a saved root time.
            if (saved === null || seconds > 0) return { seconds, source: 'passages' };
        }
        return saved === null ? null : { seconds: saved, source: 'record' };
    }

    formatDuration(duration) {
        if (duration === null) return '未知（未保存）';
        return `${duration.seconds}秒${duration.source === 'passages' ? '（各篇合计）' : ''}`;
    }

    escapeMarkdownText(value) {
        return String(value).replace(/[\r\n]+/g, ' ').replace(/([\\`*_{}\[\]<>#|])/g, '\\$1');
    }

    resolveScoreMetrics(record) {
        const counts = window.AnswerComparisonUtils.resolveRecordCounts(record);
        const correct = counts.correct ?? '未知';
        const total = counts.total ?? '未知';
        const percentage = counts.correct !== null && counts.total !== null && counts.total > 0
            ? Math.round(counts.correct / counts.total * 100) : '未知';
        return { correct, total, percentage };
    }

    /**
     * 生成答题表格
     */
    generateAnswerTable(realData, record) {
        const source = { ...record, realData: realData || record?.realData };
        const comparison = source.answerComparison || source.realData?.answerComparison;
        if (comparison && Object.keys(comparison).length > 0) {
            return this.generateTableFromComparison(comparison, source);
        }
        return this.generateTableFromRecord(source);
    }

    /**
     * 从answerComparison生成表格
     */
    generateTableFromComparison(answerComparison, record = null) {
        // Keep the original snapshots: filling missing display answers first could
        // turn an incomplete stored verdict into apparently valid grading evidence.
        return this.generateTableFromRecord({ ...record, answerComparison });
    }

    generateTableFromRecord(record) {
        try {
            const utils = window.AnswerComparisonUtils;
            if (!utils || typeof utils.getNormalizedEntries !== 'function') {
                throw new Error('MarkdownExporter requires AnswerComparisonUtils.getNormalizedEntries');
            }
            // History owns snapshot/provenance validation, canonical answer-map
            // precedence and legacy matching. Export only formats its outcomes.
            const entries = utils.getNormalizedEntries(record);
            return this.generateScopedTables(entries);
        } catch (error) {
            console.error('[MarkdownExporter] 生成答题表格失败:', error);
            return '答题详情生成失败\n';
        }
    }

    generateScopedTables(entries, level = 4) {
        const groups = new Map();
        for (const entry of entries) {
            const scope = entry.sourceEntryKey || '';
            if (!groups.has(scope)) groups.set(scope, []);
            groups.get(scope).push(entry);
        }
        let markdown = '';
        for (const [scope, rows] of groups) {
            if (scope) {
                markdown += `${'#'.repeat(Math.min(level, 6))} 篇章: ${this.escapeMarkdownText(scope)}\n\n`;
            } else if (groups.size > 1) {
                markdown += `${'#'.repeat(Math.min(level, 6))} 未归属篇章的答案\n\n`;
            }
            markdown += '| Question | Your Answer | Correct Answer | Result |\n';
            markdown += '| -------- | ----------- | -------------- | ------ |\n';
            for (const entry of rows) {
                const label = entry.sourceEntryKey && entry.questionNumber == null
                    ? entry.canonicalKey.split('::').pop().replace(/^q/i, '').toUpperCase() : entry.displayNumber;
                const question = this.cleanAnswerText(label);
                const userAnswer = this.cleanAnswerText(entry.userAnswer);
                const correctAnswer = this.cleanAnswerText(entry.correctAnswer);
                markdown += `| ${question} | ${userAnswer} | ${correctAnswer} | ${this.formatAnswerOutcome(entry)} |\n`;
            }
            markdown += '\n';
        }
        return markdown;
    }

    formatAnswerOutcome(entry) {
        if (entry.partialCorrectCount > 0 && (entry.partialCorrectCount < entry.weight || entry.isCorrect === false)) {
            return `Partial ${entry.partialCorrectCount}/${entry.weight}`;
        }
        if (!entry.hasUserAnswer) return 'No Answer';
        if (entry.isCorrect === true) return '✓';
        if (entry.isCorrect === false) return '✗';
        return 'Unknown';
    }

    /**
     * 清理答案文本，避免Markdown格式问题
     */
    cleanAnswerText(text) {
        if (!text) return '';
        
        return String(text)
            .replace(/\|/g, '\\|')  // 转义管道符
            .replace(/\n/g, ' ')    // 替换换行符
            .replace(/\r/g, '')     // 移除回车符
            .trim();
    }

    /**
     * 获取正确答案
     */
    getCorrectAnswers(record) {
        const coreContracts = window.PracticeCore && window.PracticeCore.contracts;
        if (!coreContracts || typeof coreContracts.resolveRecordCorrectAnswerMap !== 'function') {
            throw new Error('MarkdownExporter requires PracticeCore.contracts.resolveRecordCorrectAnswerMap');
        }
        const correctAnswers = coreContracts.resolveRecordCorrectAnswerMap(record);
        if (Object.keys(correctAnswers).length > 0) {
            return correctAnswers;
        }
        
        // fallback：若answers有值且无正确答案，至少返回题号以生成表格
        if (record.answers && Object.keys(record.answers).length > 0) {
            const stub = {};
            Object.keys(record.answers).forEach(key => { stub[key] = ''; });
            return stub;
        }
        
        console.warn('[MarkdownExporter] 未找到正确答案数据，记录ID:', record.id);
        return {};
    }

    /**
     * 提取题目编号
     */
    extractQuestionNumbers(userAnswers, correctAnswers, comparison = {}) {
        const allQuestions = new Set();
        
        const addFrom = (obj) => {
            Object.keys(obj || {}).forEach(key => {
                const num = this.extractNumber(key);
                if (num) allQuestions.add(num);
            });
        };
        
        // 从用户答案/正确答案提取
        addFrom(userAnswers || {});
        addFrom(correctAnswers || {});
        addFrom(comparison || {});
        
        // 如果没有找到题目，生成默认序号
        if (allQuestions.size === 0) {
            const maxQuestions = Math.max(
                Object.keys(userAnswers).length,
                Object.keys(correctAnswers).length,
                13 // 默认最大题目数
            );
            for (let i = 1; i <= maxQuestions; i++) {
                allQuestions.add(i);
            }
        }
        
        return Array.from(allQuestions).sort((a, b) => a - b);
    }

    /**
     * 从键名中提取数字
     */
    extractNumber(key) {
        const match = key.match(/(\d+)/);
        return match ? parseInt(match[1]) : null;
    }

    /**
     * 获取用户答案
     */
    getUserAnswer(answers, questionNum) {
        // 尝试不同的键名格式
        const possibleKeys = [`q${questionNum}`, `question${questionNum}`, questionNum.toString()];
        
        for (const key of possibleKeys) {
            if (answers[key] !== undefined) {
                const answer = answers[key];
                // 如果是数组（历史记录），取最后一个
                if (Array.isArray(answer)) {
                    return answer[answer.length - 1]?.value || answer[answer.length - 1];
                }
                return answer;
            }
        }
        
        return null;
    }

    /**
     * 获取正确答案
     */
    getCorrectAnswer(correctAnswers, questionNum) {
        const possibleKeys = [`q${questionNum}`, `question${questionNum}`, questionNum.toString()];
        
        for (const key of possibleKeys) {
            if (correctAnswers[key] !== undefined) {
                return correctAnswers[key];
            }
        }
        
        return null;
    }

    /**
     * 显示进度指示器
     */
    showProgressIndicator() {
        // 移除已存在的进度指示器
        this.hideProgressIndicator();
        
        const progressHtml = `
            <div id="export-progress-overlay" style="
                position: fixed;
                top: 0;
                left: 0;
                width: 100%;
                height: 100%;
                background: rgba(0, 0, 0, 0.5);
                display: flex;
                justify-content: center;
                align-items: center;
                z-index: 10000;
            ">
                <div style="
                    background: white;
                    padding: 20px;
                    border-radius: 8px;
                    text-align: center;
                    min-width: 300px;
                ">
                    <div style="margin-bottom: 15px;">
                        <div style="
                            width: 40px;
                            height: 40px;
                            border: 4px solid #f3f3f3;
                            border-top: 4px solid #3498db;
                            border-radius: 50%;
                            animation: spin 1s linear infinite;
                            margin: 0 auto;
                        "></div>
                    </div>
                    <div id="export-progress-text">正在准备导出...</div>
                </div>
            </div>
            <style>
                @keyframes spin {
                    0% { transform: rotate(0deg); }
                    100% { transform: rotate(360deg); }
                }
            </style>
        `;
        
        document.body.insertAdjacentHTML('beforeend', progressHtml);
    }

    /**
     * 更新进度文本
     */
    updateProgress(text) {
        const progressText = document.getElementById('export-progress-text');
        if (progressText) {
            progressText.textContent = text;
        }
    }

    /**
     * 隐藏进度指示器
     */
    hideProgressIndicator() {
        const overlay = document.getElementById('export-progress-overlay');
        if (overlay) {
            overlay.remove();
        }
    }

    /**
     * 下载 Markdown 文件
     */
    downloadMarkdownFile(content) {
        try {
            const blob = new Blob([content], { type: 'text/markdown;charset=utf-8' });
            const url = URL.createObjectURL(blob);
            const a = document.createElement('a');
            
            a.href = url;
            a.download = `ielts-practice-records-${new Date().toISOString().split('T')[0]}.md`;
            document.body.appendChild(a);
            a.click();
            document.body.removeChild(a);
            URL.revokeObjectURL(url);
            
            console.log('[MarkdownExporter] 文件下载完成');
        } catch (error) {
            console.error('[MarkdownExporter] 文件下载失败:', error);
            throw error;
        }
    }
}

// 导出类
window.MarkdownExporter = MarkdownExporter;
