<template>
  <div v-if="open" class="dialog-overlay suite-overlay" @click.self="$emit('close')" @keydown.esc="$emit('close')">
    <section ref="dialog" class="surface suite-dialog" role="dialog" aria-modal="true" aria-labelledby="suite-title" tabindex="-1" @keydown.tab="trapTab">
      <header><h2 id="suite-title">{{ prepared ? '选择练习模式' : '阅读组卷' }}</h2><button type="button" class="btn btn-ghost" :disabled="busy" aria-label="关闭组卷" @click="$emit('close')">×</button></header>
      <template v-if="!prepared">
        <div class="suite-methods">
          <button type="button" class="btn btn-secondary" :disabled="busy" data-suite-custom @click="$emit('custom')">自由组卷<small>到题库选择 P1、P2、P3</small></button>
          <button type="button" class="btn btn-secondary" :disabled="busy" data-suite-random :aria-pressed="random" @click="random = true">随机组卷<small>每个 Part 优先抽取未做题</small></button>
        </div>
        <template v-if="random">
          <button class="btn btn-ghost" type="button" :aria-expanded="filtersOpen" @click="filtersOpen = !filtersOpen">筛选 · {{ frequencyLabel }} · {{ sourceLabel }}</button>
          <div v-if="filtersOpen" class="suite-filters">
            <label>频率<select :disabled="busy" :value="frequency" @change="$emit('update:frequency', $event.target.value)"><option value="high">仅高频</option><option value="high_medium">高频＋次高频</option><option value="all">全部频率</option></select></label>
            <label>题源<select :disabled="busy" :value="source" @change="$emit('update:source', $event.target.value)"><option value="all">全部本地</option><option value="builtin">内置题库</option><option value="imported">已导入题库</option></select></label>
          </div>
          <p>九分学长、爱听写暂不支持自由组卷。PDF 和精读材料不进入抽题范围。</p>
          <button class="btn btn-primary" type="button" :disabled="busy" data-suite-prepare @click="$emit('prepare')">{{ busy ? '正在选题…' : '生成三篇预览' }}</button>
        </template>
      </template>
      <template v-else>
        <ol class="suite-preview"><li v-for="p in prepared.passages" :key="p.assetId"><b>{{ p.category }}</b> {{ p.title }} <small>{{ p.questionCount }} 题</small></li></ol>
        <p v-if="prepared.repeatedCategories.length" role="status">{{ prepared.repeatedCategories.join('、') }} 范围内的题目均已完成，本次包含做过的题。</p>
        <div class="suite-flow-options">
          <button v-for="option in modes" :key="option.value" class="btn btn-secondary" type="button" :disabled="busy" :aria-pressed="mode === option.value" :data-suite-flow-mode="option.value" @click="$emit('update:mode', option.value)">{{ option.label }}<small>{{ option.description }}</small></button>
        </div>
        <p>模式在本次练习中固定。离开时保存并暂停，回来可以继续。</p>
        <footer><button class="btn btn-secondary" type="button" :disabled="busy" @click="$emit('back')">返回选题</button><button class="btn btn-primary" type="button" :disabled="busy" data-suite-start @click="$emit('start')">{{ busy ? '正在准备…' : '开始练习' }}</button></footer>
      </template>
      <p v-if="error" role="alert" class="inline-message-error">{{ error }}</p>
    </section>
  </div>
</template>
<script setup>
import { computed, nextTick, ref, watch } from 'vue'
const props = defineProps({ open: Boolean, prepared: Object, busy: Boolean, error: String, frequency: String, source: String, mode: String })
defineEmits(['close', 'custom', 'prepare', 'back', 'start', 'update:frequency', 'update:source', 'update:mode'])
const random = ref(false), filtersOpen = ref(false), dialog = ref(null)
let opener
watch(() => props.open, async (open) => { if (open) { opener = document.activeElement; await nextTick(); dialog.value?.focus() } else opener?.focus?.() })
const frequencyLabel = computed(() => ({ high: '仅高频', high_medium: '高频＋次高频', all: '全部频率' })[props.frequency])
const sourceLabel = computed(() => ({ all: '全部本地', builtin: '内置题库', imported: '已导入题库' })[props.source])
const modes = [{ value: 'simulation', label: '模拟机考', description: '60 分钟 · 自由切篇 · 整套交卷' }, { value: 'classic', label: '经典练习', description: '正计时 · 逐篇提交 · 自动继续' }, { value: 'stationary', label: '驻足回顾', description: '正计时 · 提交后回顾 · 手动继续' }]
function trapTab(event) {
  const nodes = [...dialog.value.querySelectorAll('button:not(:disabled), select')]
  const first = nodes[0], last = nodes.at(-1)
  if (event.shiftKey && (document.activeElement === first || document.activeElement === dialog.value)) { event.preventDefault(); last?.focus() }
  else if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first?.focus() }
}
</script>
<style scoped>
.suite-overlay { position: fixed; inset: 0; z-index: 1000; display: grid; place-items: center; padding: 20px; background: var(--lg-bg-scrim); }
.suite-dialog { width: min(720px, 100%); max-height: 90dvh; overflow: auto; padding: 24px; display: grid; gap: 20px; background: var(--anth-surface-raised, white); }
header, footer { display: flex; align-items: center; justify-content: space-between; gap: 16px; }
.suite-methods, .suite-flow-options, .suite-filters { display: flex; flex-wrap: wrap; gap: 12px; }
.suite-methods > *, .suite-flow-options > *, .suite-filters > * { flex: 1; min-width: 170px; }
.suite-methods > button, .suite-flow-options > button { height: auto; min-height: 94px; padding: 14px; display: flex; flex-direction: column; align-items: flex-start; justify-content: flex-start; white-space: normal; text-align: left; line-height: 1.5; }
button small { display: block; white-space: normal; margin-top: 8px; font-weight: normal; }
button[aria-pressed=true] { outline: 2px solid var(--primary-color); }
label { display: grid; gap: 8px; } select { padding: 8px; } p, small { color: var(--text-secondary); }
.suite-preview { padding-left: 20px; display: grid; gap: 12px; } .suite-preview li { overflow-wrap: anywhere; }
</style>
