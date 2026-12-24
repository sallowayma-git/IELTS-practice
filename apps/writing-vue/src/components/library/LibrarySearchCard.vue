<template>
  <div class="library-search-card">
    <div class="library-search-card__top">
      <header class="library-search-card__heading">
        <slot name="heading" />
      </header>
      <div class="library-search-card__search" role="search" :aria-label="searchLabel">
        <svg class="library-search-card__icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true">
          <circle cx="11" cy="11" r="7"></circle>
          <path d="m20 20-4-4"></path>
        </svg>
        <slot name="search" />
      </div>
    </div>
    <slot />
  </div>
</template>

<script setup>
defineProps({ searchLabel: { type: String, required: true } })
</script>

<style scoped>
.library-search-card {
  display: grid;
  gap: var(--anth-space-3);
  min-width: 0;
  padding: var(--anth-space-4) var(--anth-space-5);
  border: var(--border-width-thin) solid var(--border-ink);
  border-radius: var(--anth-radius-card);
  background: var(--anth-surface);
  box-shadow: var(--anth-shadow-1);
}

.library-search-card__top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: var(--anth-space-2) var(--anth-space-4);
  padding-bottom: var(--anth-space-3);
  border-bottom: 1.5px dashed var(--anth-rule-strong);
}

.library-search-card__heading {
  display: grid;
  gap: var(--anth-space-1);
  min-width: 0;
}

.library-search-card__heading :slotted(h1) {
  margin: 0;
  color: var(--anth-ink);
  font-family: var(--anth-font-serif);
  font-size: var(--anth-text-h1-size);
  font-weight: var(--anth-weight-display, var(--anth-weight-bold));
  line-height: var(--anth-text-h1-line);
  letter-spacing: var(--anth-tracking-h1);
}

.library-search-card__search {
  position: relative;
  flex: 0 1 clamp(16rem, 42%, 27rem);
  min-width: 0;
  max-width: 100%;
  margin-inline-start: auto;
}

.library-search-card__search :slotted(.input) {
  width: 100%;
  padding-inline-start: 36px;
}

.library-search-card__icon {
  position: absolute;
  inset-inline-start: 12px;
  top: 50%;
  width: 15px;
  height: 15px;
  color: var(--anth-ink-muted);
  transform: translateY(-50%);
  pointer-events: none;
}

/* Compact: the card is one row; the page's sub-navigation already names it. */
@media (max-width: 1100px), (max-height: 800px) {
  .library-search-card {
    position: relative;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--anth-space-2);
    padding: var(--anth-space-2) var(--anth-space-3);
  }

  .library-search-card > :slotted(:not(.library-toolbar)) { flex: 1 0 100%; }
  .library-search-card__top { display: contents; }

  .library-search-card__heading {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .library-search-card__search { flex: 1 1 0; margin: 0; }
  .library-search-card__search :slotted(.input) { height: 40px; }
}

@media ((max-width: 1100px) or (max-height: 800px)) and (pointer: coarse), (max-width: 640px) {
  .library-search-card__search :slotted(.input) { height: 44px; }
}
</style>
