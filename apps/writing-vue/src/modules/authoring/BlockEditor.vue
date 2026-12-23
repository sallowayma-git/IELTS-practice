<template>
  <div class="block" :data-path="path">
    <div class="block__head">
      <strong>{{ name }}</strong>
      <ItemActions :name="name" :index="index" :count="count"
        @move="editor.edit((paper) => moveItem(paper, list, index, $event))"
        @remove="editor.edit((paper) => removeItem(paper, list, index))" />
    </div>

    <MarkupField v-if="block.type === 'text' || block.type === 'heading'" :path="`${path}.text`" :label="name"
      :rows="block.type === 'text' ? 3 : 1" />

    <template v-else-if="block.type === 'list' || block.type === 'flow'">
      <div v-for="(item, at) in block[itemsKey]" :key="at" class="block__row">
        <MarkupField :path="`${path}.${itemsKey}.${at}`" :label="itemName(at)" :rows="1" />
        <ItemActions :name="itemName(at)" :index="at" :count="block[itemsKey].length"
          @move="editor.edit((paper) => moveItem(paper, `${path}.${itemsKey}`, at, $event))"
          @remove="editor.edit((paper) => removeItem(paper, `${path}.${itemsKey}`, at))" />
      </div>
      <div>
        <button class="btn btn-ghost btn-sm" type="button" @click="editor.edit((paper) => insertItem(paper, `${path}.${itemsKey}`, ''))">
          {{ block.type === 'list' ? t('authoring.add-item') : t('authoring.add-step') }}
        </button>
      </div>
    </template>

    <template v-else-if="block.type === 'table'">
      <label class="block__check">
        <input type="checkbox" :checked="block.header" @change="editor.edit((paper) => setAt(paper, `${path}.header`, $event.target.checked))" />
        {{ t('authoring.header-row') }}
      </label>
      <div class="block__table">
        <table>
          <thead>
            <tr>
              <th v-for="(cell, column) in block.rows[0] ?? []" :key="column" scope="col">
                <ItemActions :name="t('authoring.column-n', { n: column + 1 })" :index="column" :count="block.rows[0].length"
                  @move="editor.edit((paper) => moveColumn(paper, path, column, $event))"
                  @remove="editor.edit((paper) => removeColumn(paper, path, column))" />
              </th>
              <td></td>
            </tr>
          </thead>
          <tbody>
            <tr v-for="(row, at) in block.rows" :key="at">
              <td v-for="(cell, column) in row" :key="column">
                <MarkupField :path="`${path}.rows.${at}.${column}`" :label="t('authoring.cell', { row: at + 1, column: column + 1 })" />
              </td>
              <td>
                <ItemActions :name="t('authoring.row-n', { n: at + 1 })" :index="at" :count="block.rows.length"
                  @move="editor.edit((paper) => moveItem(paper, `${path}.rows`, at, $event))"
                  @remove="editor.edit((paper) => removeItem(paper, `${path}.rows`, at))" />
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <div class="block__row">
        <button class="btn btn-ghost btn-sm" type="button" @click="addRow">{{ t('authoring.add-row') }}</button>
        <button class="btn btn-ghost btn-sm" type="button" @click="editor.edit((paper) => addColumn(paper, path))">{{ t('authoring.add-column') }}</button>
      </div>
    </template>

    <template v-else-if="block.type === 'image'">
      <img class="block__image" :src="editor.paper.value.images[block.imageId]" :alt="block.alt" />
      <label class="field">
        <span class="field-label">{{ t('authoring.picture-description') }}</span>
        <input class="input" type="text" :value="block.alt"
          @input="editor.edit((paper) => setAt(paper, `${path}.alt`, $event.target.value), `${path}.alt`)" />
      </label>
    </template>
  </div>
</template>

<script setup>
import { computed, inject } from 'vue'
import { t } from '@/i18n/index.js'
import ItemActions from './ItemActions.vue'
import MarkupField from './MarkupField.vue'
import { addColumn, insertItem, moveColumn, moveItem, removeColumn, removeItem, setAt } from './paper.js'

const props = defineProps({
  block: { type: Object, required: true },
  list: { type: String, required: true },
  index: { type: Number, required: true },
  count: { type: Number, required: true }
})

const editor = inject('examEditor')
const path = computed(() => `${props.list}.${props.index}`)
const name = computed(() => t(`authoring.block-${props.block.type}`))
const itemsKey = computed(() => props.block.type === 'list' ? 'items' : 'steps')

const itemName = (at) => t(props.block.type === 'list' ? 'authoring.item-n' : 'authoring.step-n', { n: at + 1 })

function addRow() {
  const width = props.block.rows[0]?.length || 2
  editor.edit((paper) => insertItem(paper, `${path.value}.rows`, Array(width).fill('')))
}
</script>

<style scoped>
.block { display: flex; flex-direction: column; gap: var(--anth-space-2); padding-top: var(--anth-space-3); border-top: 1px solid var(--anth-rule); }
.block__head { display: flex; align-items: center; justify-content: space-between; gap: var(--anth-space-3); }
.block__row { display: flex; align-items: flex-end; gap: var(--anth-space-2); }
.block__row > .field { flex: 1; }
.block__check { display: inline-flex; align-items: center; gap: var(--anth-space-2); }
.block__table { overflow-x: auto; }
.block__table td { min-width: 160px; padding: var(--anth-space-1); vertical-align: top; }
.block__table td:last-child { min-width: 0; vertical-align: middle; }
.block__image { align-self: flex-start; max-width: 100%; max-height: 320px; }
</style>
