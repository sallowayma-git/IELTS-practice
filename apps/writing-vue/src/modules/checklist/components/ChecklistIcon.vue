<template>
  <svg class="cl-icon" viewBox="0 0 20 20" width="18" height="18" aria-hidden="true" focusable="false">
    <path :d="PATHS[name]" :fill="filled ? 'currentColor' : 'none'" stroke="currentColor" stroke-width="1.5"
      stroke-linecap="round" stroke-linejoin="round" />
  </svg>
</template>

<script setup>
defineProps({ name: { type: String, required: true }, filled: { type: Boolean, default: false } })

const CALENDAR = 'M4 5.5h12a1 1 0 0 1 1 1V16a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6.5a1 1 0 0 1 1-1ZM3 8.5h14M6.5 3.5v3m7-3v3'
const PATHS = {
  today: 'M10 13.2a3.2 3.2 0 1 0 0-6.4 3.2 3.2 0 0 0 0 6.4ZM10 2.5v1.6m0 11.8v1.6M2.5 10h1.6m11.8 0h1.6M4.7 4.7l1.1 1.1m8.4 8.4 1.1 1.1m0-10.6-1.1 1.1m-8.4 8.4-1.1 1.1',
  tomorrow: 'M3 16.5h14M5.5 13.5a4.5 4.5 0 0 1 9 0M10 2.5v4m0-4L8 4.5m2-2 2 2M3.2 8.8l1.2 1m12.4-1-1.2 1',
  skip: `${CALENDAR}M7 12.7h5.5m0 0-1.8-1.8m1.8 1.8-1.8 1.8`,
  calendar: `${CALENDAR}M6.5 11.5h.1m3.4 0h.1m3.4 0h.1m-7 2.8h.1m3.4 0h.1`,
  clear: `${CALENDAR}M8 11.2l4 3.6m0-3.6-4 3.6`,
  flag: 'M5 17.5v-14m0 .5c3-1.5 5 1.5 10 0v7.5c-5 1.5-7-1.5-10 0',
  subtask: 'M4.5 3.5v9a2 2 0 0 0 2 2H9M4.5 7.5H9M11.5 7.5H16m-4.5 7H16',
  parent: 'M6.5 3.5H15a1.5 1.5 0 0 1 0 5H6.5a1.5 1.5 0 0 1 0-5Zm-1.5 5v4a2 2 0 0 0 2 2h1m2.5 -2h5a1.5 1.5 0 0 1 0 5h-5a1.5 1.5 0 0 1 0-5Z',
  pin: 'M4 3.5h12M10 17V7m0 0L6 11m4-4 4 4',
  abandon: 'M5 3.500h10A1.5 1.5 0 0 1 16.5 5v10a1.5 1.5 0 0 1-1.5 1.500H5A1.5 1.5 0 0 1 3.5 15V5A1.5 1.5 0 0 1 5 3.500Zm2.7 4.2 4.6 4.600m0-4.6-4.6 4.6',
  reopen: 'M4.5 8.500h7a4 4 0 0 1 0 8H7m-2.5-8L7.5 5.500m-3 3 3 3',
  move: 'M3 6.500V5a1 1 0 0 1 1-1h3.500l1.8 2H16a1 1 0 0 1 1 1v8a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6.500Zm4.5 4.500H13m0 0-2-2m2 2-2 2',
  focus: 'M10 17a7 7 0 1 0 0-14 7 7 0 0 0 0 14Zm0-4.800a2.2 2.2 0 1 0 0-4.4 2.2 2.2 0 0 0 0 4.400Z',
  delete: 'M3.5 5.500h13M8 3h4M5 5.500l.700 10.600a1 1 0 0 0 1 .900h6.600a1 1 0 0 0 1-.900L15 5.500M8.3 8.500v5m3.4-5v5',
  right: 'm8 5.5 4.5 4.500L8 14.5',
  left: 'M12 5.5 7.5 10l4.5 4.5',
  repeat: 'M4 9V8a3 3 0 0 1 3-3h8m0 0-2-2m2 2-2 2m3 4v1a3 3 0 0 1-3 3H5m0 0 2-2m-2 2 2 2',
  more: 'M5 10h.1m4.9 0h.1m4.9 0h.1',
  plus: 'M10 4.500v11M4.5 10h11',
  close: 'm5.5 5.5 9 9m0-9-9 9',
  week: `${CALENDAR}M6.8 12.8l2.2 2 4-4`,
  inbox: 'M3 11.5 5 4.800a1 1 0 0 1 1-.8h8a1 1 0 0 1 1 .8l2 6.700V15a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-3.500Zm0 0h4l1 2h4l1-2h4',
  note: 'M5 6h10M5 10h10M5 14h6',
  check: 'm5 10.5 3.5 3.500L15 6.5',
  play: 'M7 4.500v11l8.5-5.500L7 4.500Z'
}
</script>
