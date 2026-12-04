#!/usr/bin/env node
import fs from 'fs';
import path from 'path';
import assert from 'assert';
import vm from 'vm';
import { fileURLToPath } from 'url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const repoRoot = path.resolve(__dirname, '..', '..', '..');

function read(relativePath) {
    return fs.readFileSync(path.join(repoRoot, relativePath), 'utf8').replace(/\r\n/g, '\n');
}

const checks = [];

function record(name, detail = {}) {
    checks.push({ name, detail });
}

function assertContains(source, snippet, message) {
    assert(source.includes(snippet), message);
}

function assertNotContains(source, snippet, message) {
    assert(!source.includes(snippet), message);
}

function loadCustomCardCalculators(source) {
    const injected = source.replace(
        '})(window);',
        [
            'global.__testCalculateReadingRadarData = calculateReadingRadarData;',
            'global.__testCalculatePracticeHeatmapData = calculatePracticeHeatmapData;',
            'global.__testFilterByExamType = filterByExamType;',
            '})(window);'
        ].join('\n')
    );
    const sandboxWindow = {};
    const context = vm.createContext({
        window: sandboxWindow,
        console,
        Date,
        Math,
        Number,
        String,
        Boolean,
        Array,
        Object,
        RegExp,
        Set,
        Map
    });
    vm.runInContext(injected, context, { filename: 'legacyViewBundle.js' });
    return {
        calculateReadingRadarData: sandboxWindow.__testCalculateReadingRadarData,
        calculatePracticeHeatmapData: sandboxWindow.__testCalculatePracticeHeatmapData,
        filterByExamType: sandboxWindow.__testFilterByExamType
    };
}

try {
    const indexHtml = read('index.html');
    const css = read('css/heroui-bridge.css');
    const source = read('js/views/legacyViewBundle.js');
    const bundle = read('js/bundles/browse.bundle.js');

    assertNotContains(indexHtml, 'id="practice-custom-widget-label"', '自定义胶囊按钮不应存在');
    assertNotContains(indexHtml, 'role="button"\n                            tabindex="0"\n                            aria-label="打开自定义练习组件选择"', '整卡不应伪装为按钮');
    assertNotContains(indexHtml, '<p class="practice-trend-card__eyebrow">Trend</p>', '练习趋势正面不应显示 Trend 英文标签');
    assertNotContains(indexHtml, '<p class="practice-trend-card__eyebrow">Focus</p>', '练习热力图正面不应显示 Focus 英文标签');
    assertContains(indexHtml, 'id="practice-heatmap"', '练习热力图容器应存在');
    assertContains(indexHtml, 'data-widget-type="heatmap"', '默认组件内容应包含热力图');
    assertContains(indexHtml, 'data-practice-widget="heatmap"', '背面组件选择入口应包含热力图');
    assertContains(indexHtml, 'practice-custom-option__icon', '背面组件选项应包含图标槽');
    assertContains(indexHtml, 'practice-custom-option__body', '背面组件选项应包含文本槽');
    assertContains(indexHtml, 'practice-custom-option__check', '背面组件选项应包含激活指示');
    assertContains(indexHtml, 'data-practice-heatmap-month="prev"', '热力图应提供上个月按钮');
    assertContains(indexHtml, 'data-practice-heatmap-month="next"', '热力图应提供下个月按钮');
    assertContains(indexHtml, 'id="practice-radar-canvas"', '阅读雷达 canvas 应存在');
    assertContains(indexHtml, 'data-practice-widget="radar"', '背面组件选择入口应包含阅读雷达');
    assertContains(indexHtml, 'data-widget-type="parts"', '自定义组件应包含 P1/P2/P3 表现面板');
    assertContains(indexHtml, 'data-practice-widget="parts"', '背面组件选择入口应包含 P1/P2/P3 表现');
    assertContains(indexHtml, 'practice-parts-p1-accuracy', 'P1 表现应展示加权正确率');
    assertContains(indexHtml, 'practice-parts-p1-score', 'P1 表现应展示得分/总分');
    assertContains(indexHtml, 'practice-custom-card__flip-btn practice-custom-card__icon-btn', '翻转按钮应复用同尺寸图标按钮');
    record('自定义卡片 DOM 结构守卫');

    assertContains(css, '.practice-custom-card__icon-btn', '图标按钮样式应存在');
    const picker = css.match(/^\.practice-custom-options\s*\{([^{}]*)\}/m)?.[1] || '';
    const option = css.match(/^\.practice-custom-option\s*\{([^{}]*)\}/m)?.[1] || '';
    assertContains(picker, 'display: grid;', '背面组件选择区应使用 grid');
    assertContains(picker, 'grid-template-columns: repeat(2, minmax(0, 1fr));', '背面组件选择区应默认使用双列布局');
    assert.match(css, /\.practice-custom-card__back\s*\{[^{}]*container-type:\s*inline-size;/,
        '组件选择区应按卡片容器宽度切换布局');
    assert.match(css, /@container\s*\(width < 16rem\)\s*\{\s*\.practice-custom-options\s*\{[^{}]*grid-template-columns:\s*minmax\(0, 1fr\);/,
        '窄容器中的组件选择区应回退到单列');
    assertContains(picker, 'min-height: 0;', '组件列表应能收缩到卡片内的可用高度');
    assertContains(picker, 'overflow: hidden auto;', '组件列表应在卡片内纵向滚动');
    assertContains(picker, 'scrollbar-width: none;', '组件列表应隐藏滚动条');
    assert.match(css, /\.practice-custom-options::-webkit-scrollbar\s*\{[^{}]*display:\s*none;/,
        '组件列表也应隐藏 WebKit 滚动条');
    assertContains(option, 'grid-template-columns: 30px minmax(0, 1fr) 12px;', '每个选项应依次保留图标、弹性文本和状态列');
    assertContains(css, '.practice-custom-option__icon', '组件选项图标样式应存在');
    assertContains(css, '.practice-custom-option__check', '组件选项激活指示样式应存在');
    assertContains(css, '.practice-custom-card__front {\n    gap: 12px;', '热力图正面应保持紧凑但不能靠强塞破坏对齐');
    assertContains(css, '.practice-trend-card__header {\n    display: flex;\n    align-items: center;', '两张洞察卡片头部应垂直居中对齐');
    assertContains(css, '.practice-trend-card__title-line {\n    display: flex;\n    flex: 1 1 auto;\n    align-items: center;', '趋势标题和指标胶囊应在同一水平线上');
    assertNotContains(css, '.practice-custom-card__front {\n    gap: 12px;\n    padding:', '自定义卡片正面不能单独改 padding 破坏标题对齐');
    assertNotContains(css, 'min-height: 372px;', '自定义卡片不能单独拉高，否则会破坏洞察卡片对齐');
    assertNotContains(css, '--practice-heatmap-cell: clamp(21px, 2.7vw, 28px);', '热力块不能靠 28px 强撑造成卡片错位');
    assertContains(css, '--practice-heatmap-cell: clamp(22px, 2.35vw, 26px);', '热力块应在原卡片高度内放大');
    assertContains(css, 'grid-template-columns: repeat(7, minmax(0, 1fr));', '热力图应使用横向 7 列月历布局');
    assertContains(css, 'grid-template-rows: repeat(var(--practice-heatmap-weeks, 5), var(--practice-heatmap-cell));', '热力图行数应随月份周数变化');
    assertContains(css, 'min-height: 194px;', '热力图主体高度应适配原卡片高度');
    assertContains(css, '.practice-heatmap__cell[data-level="4"]', '热力图深色等级样式应存在');
    assertContains(css, '.practice-heatmap__cell::after', '热力图悬浮提示样式应存在');
    assertContains(css, '.practice-radar-summary', '雷达摘要样式应存在');
    assertContains(css, '/* The rotor already lives inside the hero card\'s padded content box. A', '正确率翻转层不能重复叠加卡片内边距');
    assertContains(css, '.practice-accuracy-card__front {\n    justify-content: flex-start;\n    align-items: flex-start;\n    text-align: left;', '正确率卡片正面应与其他统计卡片保持左上对齐');
    assertContains(css, '.practice-parts-widget__row[hidden] {\n    display: none;', '听力视图隐藏的 P1/P2/P3 行必须有显式 [hidden] 规则，否则会被 display: grid 覆盖');
    record('自定义卡片 CSS 守卫');

    assertContains(source, "this.activeWidget = loadPersistedPracticeWidget() || options.defaultWidget || 'heatmap'", '自定义卡片应优先沿用持久化的选中组件，缺失时才回退默认热力图');
    assertContains(source, 'function loadPersistedPracticeWidget()', '自定义卡片应提供读取持久化组件的函数');
    assertContains(source, 'function persistPracticeWidget(widget)', '自定义卡片应提供写入持久化组件的函数');
    assertContains(source, "persistPracticeWidget(widget);", '切换组件时应写回持久化，刷新后才能保持选中');
    assertContains(source, 'window.AppData.preferences.getPracticeWidget()', '自定义卡片应通过 AppData.preferences 读取组件偏好');
    assertContains(source, 'window.AppData.preferences.setPracticeWidget(widget)', '自定义卡片应通过 AppData.preferences 保存组件偏好');
    assertNotContains(source, 'practice_custom_widget', '运行期组件偏好不能继续持有 v1 物理 key');
    assertContains(source, 'function calculatePracticeHeatmapData(records, monthDate)', '热力图数据聚合函数应存在');
    assertContains(source, 'aggregatePracticeHeatmapSets(records, monthStart)', '热力图应按套数聚合练习记录');
    assertContains(source, "event.target.closest('[data-practice-heatmap-month]')", '月份按钮事件应单独绑定');
    assertContains(source, 'button.dataset.tooltip = cell.label', '热力图块应写入悬浮提示文案');
    assertContains(source, 'button.style.gridColumn = String(cell.weekday + 1);', '热力图应按星期横向铺开');
    assertContains(source, 'button.style.gridRow = String(cell.week + 1);', '热力图应按周数纵向换行');
    assertNotContains(source, 'button.style.gridColumn = String(cell.week + 1);', '热力图不能继续使用竖向周列布局');
    assertContains(source, 'averageSetsPerActiveDay', '热力图深浅应按用户每日平均做题套数动态渲染');
    assertNotContains(source, 'resolvePracticeHeatmapQuestionCount(record)', '热力图不能继续按题目数量聚合');
    assertContains(source, 'function calculateReadingRadarData(records)', '雷达数据聚合函数应存在');
    assertContains(source, 'buildReadingQuestionTypeMap(record)', '雷达应从阅读题组建立题型映射');
    assertContains(source, 'window.__READING_EXAM_DATA__', '雷达应使用阅读题库注册数据兜底');
    assertContains(source, 'record.questionTypeMap', '雷达应优先读取记录自带 questionTypeMap');
    assertContains(source, 'getDetailSources(record)', '雷达应从 answerDetails/scoreInfo.details 提取错题');
    assertContains(source, 'addPerformanceCounts(counts, performanceMap)', '雷达应优先使用 questionTypePerformance');
    assertContains(source, "questionTypeAliases[compact] || questionTypeAliases[token] || 'other'", '未知题型必须归入固定 other 枚举，不能生成不可渲染分类');
    assertContains(source, "event.target.closest('.practice-custom-card__flip-btn')", '翻转只应绑定右上角按钮');
    assertContains(source, 'event.stopPropagation();', '整卡其他区域点击应阻止冒泡且不翻转');
    assertContains(source, "var SUPPORTED_PRACTICE_WIDGETS = ['heatmap', 'priority', 'radar', 'parts', 'review']", '组件偏好应支持 P1/P2/P3 表现');
    assertContains(source, 'PracticePriorityRenderer.prototype._renderParts', '组件渲染器应提供 P1/P2/P3 表现渲染');
    assertContains(source, "global.ReadingAnalytics.aggregate(this.partsRecords, { recordType: 'all' })", 'P1/P2/P3 表现应基于完整正式阅读记录复用阅读加权统计服务');
    assertContains(source, 'this.partsRecords = Array.isArray(options.partsRecords)', 'P1/P2/P3 表现应与历史搜索结果解耦');
    assertContains(source, "'Score', possible > 0", 'P1/P2/P3 即使得分为 0 也应显示得分/总分，而不是误报暂无成绩');
    assertContains(source, "var listening = this.examType === 'listening'", '听力筛选下应识别 P1/P2/P3 不适用状态');
    record('自定义卡片业务逻辑守卫');

    const { calculateReadingRadarData, calculatePracticeHeatmapData, filterByExamType } = loadCustomCardCalculators(source);
    assert.strictEqual(typeof calculatePracticeHeatmapData, 'function', '热力图聚合函数应可被测试提取');
    const heatmapData = calculatePracticeHeatmapData([
        { id: 'h1', date: '2026-05-01T08:00:00', totalQuestions: 13 },
        { id: 'h2', startTime: '2026-05-01T11:00:00', scoreInfo: { total: 7 } },
        { id: 'h3', endTime: '2026-05-12T16:00:00', realData: { totalQuestions: 5 } },
        { id: 'h4', realData: { completedAt: '2026-04-30T23:00:00', totalQuestions: 9 } }
    ], new Date('2026-05-15T00:00:00.000Z'));
    const mayFirst = heatmapData.cells.find((cell) => cell.dateKey === '2026-05-01');
    const mayTwelfth = heatmapData.cells.find((cell) => cell.dateKey === '2026-05-12');
    assert.strictEqual(heatmapData.monthStart.getFullYear(), 2026, '热力图月份年份应来自选中月份');
    assert.strictEqual(heatmapData.monthStart.getMonth(), 4, '热力图月份应来自选中月份');
    assert.strictEqual(heatmapData.total, 3, '热力图应只统计选中月份的做题套数');
    assert.strictEqual(heatmapData.activeDays, 2, '热力图应统计活跃天数');
    assert.strictEqual(mayFirst.count, 2, '同一天多条记录的做题套数应累加');
    assert.strictEqual(mayTwelfth.count, 1, '单日做题套数应写入对应热力块');
    assert.strictEqual(heatmapData.averageSetsPerActiveDay, 4 / 3, '热力图颜色基准应使用全局活跃日每日平均套数');
    assert(mayFirst.level > mayTwelfth.level, '做题量更多的日期颜色等级应更深');
    record('热力图月份聚合回归守卫');

    // 回归守卫：记录被重新保存后 updatedAt/createdAt/metadata.createdAt 会刷新为“今天”，
    // 热力图必须仍按真正的练习发生时间（date/startTime/endTime）按日聚合，而不是塌缩到今天。
    const today = new Date();
    const todayIso = today.toISOString();
    const todayKey = today.getFullYear() + '-' + String(today.getMonth() + 1).padStart(2, '0') + '-' + String(today.getDate()).padStart(2, '0');
    const historicalMonth = new Date(today.getFullYear(), today.getMonth() - 1, 1);
    const historicalDate = new Date(historicalMonth.getFullYear(), historicalMonth.getMonth(), 10, 9, 0, 0);
    const historicalIso = historicalDate.toISOString();
    const historicalKey = historicalDate.getFullYear() + '-' + String(historicalDate.getMonth() + 1).padStart(2, '0') + '-' + String(historicalDate.getDate()).padStart(2, '0');
    const refreshedHeatmap = calculatePracticeHeatmapData([
        {
            id: 'refreshed1',
            date: historicalIso,
            startTime: historicalIso,
            endTime: historicalIso,
            updatedAt: todayIso,
            createdAt: todayIso,
            metadata: { createdAt: todayIso, completedAt: historicalIso },
            realData: { totalQuestions: 6 }
        },
        {
            id: 'refreshed2',
            date: historicalIso,
            updatedAt: todayIso,
            metadata: { createdAt: todayIso }
        }
    ], historicalMonth);
    const refreshedCell = refreshedHeatmap.cells.find((cell) => cell.dateKey === historicalKey);
    const todayCell = refreshedHeatmap.cells.find((cell) => cell.dateKey === todayKey);
    assert.strictEqual(refreshedHeatmap.total, 2, '热力图应按练习发生时间统计历史记录，而非被 updatedAt 带到今天');
    assert.strictEqual(refreshedCell && refreshedCell.count, 2, '历史练习记录应聚合到其真正的练习日期');
    assert.ok(!todayCell || todayCell.count === 0, '刷新后的记账时间 updatedAt/createdAt 不得污染今天的热力块');
    record('热力图时间字段优先级回归守卫');

    assert.strictEqual(typeof calculateReadingRadarData, 'function', '雷达聚合函数应可被测试提取');
    const radarData = calculateReadingRadarData([{
        id: 'radar_question_type_regression',
        type: 'reading',
        examId: 'p1-low-radar',
        date: '2026-05-24T00:00:00.000Z',
        questionTypeMap: {
            q1: 'true_false_not_given',
            q2: 'short_answer',
            q3: 'sentence_completion'
        },
        scoreInfo: {
            details: {
                q1: { questionId: 'q1', userAnswer: 'FALSE', correctAnswer: 'TRUE', isCorrect: false },
                q2: { questionId: 'q2', userAnswer: 'museum', correctAnswer: 'library', isCorrect: false },
                q3: { questionId: 'q3', userAnswer: 'river', correctAnswer: 'river', isCorrect: true }
            }
        }
    }]);
    const radarCounts = Object.fromEntries(radarData.dataPoints.map((point) => [point.label, point.value]));
    assert.strictEqual(radarCounts['判断题'], 1, 'q1 应按 questionTypeMap 计入判断题错题');
    assert.strictEqual(radarCounts['简答题'], 1, 'q2 应按 questionTypeMap 计入简答题错题');
    assert.strictEqual(radarCounts['其他题型'] || 0, 0, '已定义题型不应落入其他题型');
    assert.strictEqual(radarData.totalErrors, 2, '雷达应只统计两道错题');
    record('雷达题型映射回归守卫');

    const lightRadarData = calculateReadingRadarData([{
        id: 'light-reading',
        type: 'reading',
        date: '2026-05-25T00:00:00.000Z',
        questionTypeErrorCounts: {
            true_false_not_given: 2,
            sentence_completion: 1
        }
    }, {
        id: 'light-suite',
        type: 'suite',
        date: '2026-05-26T00:00:00.000Z',
        suiteEntrySummaries: [{
            examId: 'suite-reading-child',
            type: 'reading',
            date: '2026-05-26T00:00:00.000Z',
            questionTypeErrorCounts: { short_answer: 3 }
        }, {
            examId: 'suite-listening-child',
            type: 'listening',
            date: '2026-05-26T00:00:00.000Z',
            questionTypeErrorCounts: { other: 9 }
        }]
    }]);
    const lightRadarCounts = Object.fromEntries(lightRadarData.dataPoints.map((point) => [point.label, point.value]));
    assert.strictEqual(lightRadarCounts['判断题'], 2, 'light summary 的判断题错题应进入雷达');
    assert.strictEqual(lightRadarCounts['句子填空'], 1, 'light summary 的句子填空错题应进入雷达');
    assert.strictEqual(lightRadarCounts['简答题'], 3, '套题 reading entry 的轻量错题应进入雷达');
    assert.strictEqual(lightRadarData.totalErrors, 6, 'listening entry 不得污染阅读雷达');
    record('雷达消费 v2 轻量错题投影回归守卫');

    const suiteFilterRecords = [{
        id: 'reading-only-suite',
        type: 'suite',
        suiteEntrySummaries: [{ type: 'reading' }]
    }, {
        id: 'listening-only-suite',
        type: 'suite',
        suiteEntrySummaries: [{ type: 'listening' }]
    }, {
        id: 'mixed-suite',
        type: 'suite',
        suiteEntrySummaries: [{ type: 'reading' }, { type: 'listening' }]
    }];
    assert.deepStrictEqual(
        filterByExamType(suiteFilterRecords, [], 'reading').map((record) => record.id),
        ['reading-only-suite', 'mixed-suite'],
        '类型筛选必须直接消费 suiteEntrySummaries 的 reading 类型'
    );
    assert.deepStrictEqual(
        filterByExamType(suiteFilterRecords, [], 'listening').map((record) => record.id),
        ['listening-only-suite', 'mixed-suite'],
        '类型筛选必须直接消费 suiteEntrySummaries 的 listening 类型'
    );
    record('套题类型筛选消费 v2 轻量 entry 投影');

    [
        "this.activeWidget = loadPersistedPracticeWidget() || options.defaultWidget || 'heatmap'",
        'function loadPersistedPracticeWidget()',
        'function persistPracticeWidget(widget)',
        'persistPracticeWidget(widget);',
        'window.AppData.preferences.getPracticeWidget()',
        'window.AppData.preferences.setPracticeWidget(widget)',
        'function calculatePracticeHeatmapData(records, monthDate)',
        'aggregatePracticeHeatmapSets(records, monthStart)',
        'averageSetsPerActiveDay',
        'practice-heatmap__cell',
        "event.target.closest('[data-practice-heatmap-month]')",
        'function calculateReadingRadarData(records)',
        'buildReadingQuestionTypeMap(record)',
        'record.questionTypeMap',
        'practice-radar-summary',
        "event.target.closest('.practice-custom-card__flip-btn')"
    ].forEach((snippet) => {
        assertContains(bundle, snippet, `browse bundle 缺少同步片段: ${snippet}`);
    });
    record('browse bundle 同步守卫');

    console.log(JSON.stringify({
        status: 'pass',
        detail: `${checks.length}/${checks.length} 测试通过`,
        passed: checks.length,
        total: checks.length
    }, null, 2));
} catch (error) {
    console.log(JSON.stringify({
        status: 'fail',
        detail: error.message,
        checks
    }, null, 2));
    process.exit(1);
}
