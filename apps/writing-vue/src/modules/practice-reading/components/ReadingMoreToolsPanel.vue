<template>
  <div id="more-view" :class="['view', 'hero-section', { active: activeView === 'more' }]" data-reading-more>
    <p class="more-view-subtitle">探索额外的学习辅助功能，助你高效备考。</p>
    <div class="more-tools-grid">
      <button class="card is-interactive tool-card" type="button" data-action="open-clock" @click="$emit('open-clock-tool', $event)">
        <div class="list-row-main tool-card-content">
          <h2>全屏时钟</h2>
          <p>全屏数字时钟，实时显示系统时间，适合专注练习时计时。</p>
        </div>
        <span class="list-row-trail tool-card-arrow" aria-hidden="true">进入 →</span>
      </button>
      <button class="card is-interactive tool-card" type="button" data-action="open-reading-memorize" @click="$emit('open-reading-memorize', $event)">
        <div class="list-row-main tool-card-content">
          <h2>阅读背题</h2>
          <p>复用统一阅读页，查看答案、解析与定位高亮，并可切换测试。</p>
        </div>
        <span class="list-row-trail tool-card-arrow" aria-hidden="true">进入 →</span>
      </button>
      <router-link class="card is-interactive tool-card" data-action="open-vocabulary" :to="{ name: 'Vocabulary', query: { from: 'more' } }">
        <div class="list-row-main tool-card-content">
          <h2>生词本</h2>
          <p>背新词、复习到期生词和管理词表。</p>
        </div>
        <span class="list-row-trail tool-card-arrow" aria-hidden="true">进入 →</span>
      </router-link>
      <router-link class="card is-interactive tool-card" data-action="open-idictation-speaking" :to="{ name: 'IdictationSpeaking' }">
        <div class="list-row-main tool-card-content">
          <h2>爱听写口语题库</h2>
          <p>查看 Part 1–3 题目、提示和示例思路。</p>
        </div>
        <span class="list-row-trail tool-card-arrow" aria-hidden="true">进入 →</span>
      </router-link>
    </div>
  </div>
</template>

<script setup>
defineProps({
  activeView: { type: String, required: true },
  icons: { type: Object, required: true }
})

defineEmits([
  'open-clock-tool',
  'open-reading-memorize'
])
</script>
