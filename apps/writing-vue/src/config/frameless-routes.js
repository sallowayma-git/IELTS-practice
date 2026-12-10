// Routes that own the whole viewport (exam skins): no shell nav, no page
// transition. Shared by App.vue (layout) and the route transition driver.
export const framelessRouteNames = new Set([
  'PracticeReading',
  'OnlineReadingSuite',
  'PracticeReadingSuite',
  'PracticeReadingSuiteReview',
  'PracticeReadingReview',
  'PracticeListening',
  'PracticeListeningReview'
])
