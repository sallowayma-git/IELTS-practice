import assert from 'node:assert/strict'
import { test } from 'node:test'
import { leaveForLan } from '../../../apps/writing-vue/src/modules/settings/lanTakeover.js'

function routerWithSave(save) {
  return {
    currentRoute: { value: { name: 'Compose' } },
    isReady: async () => {},
    beforeResolve(guard) {
      this.guard = guard
      return () => { this.guard = null }
    },
    async push(target) {
      const route = { name: 'Settings', ...target }
      if (!await save() || !this.guard(route)) return { type: 4 }
      this.currentRoute.value = route
    }
  }
}

test('aborted navigation and thrown save errors both veto takeover', async () => {
  for (const save of [async () => false, async () => { throw new Error('save failed') }]) {
    const router = routerWithSave(save)
    assert.equal(await leaveForLan(router, () => true), false)
    assert.equal(router.currentRoute.value.name, 'Compose')
    assert.equal(router.guard, null)
  }
})

test('a cancelled request cannot complete a delayed navigation or authorize its successor', async () => {
  let active = true
  const router = routerWithSave(async () => {
    active = false
    return true
  })
  assert.equal(await leaveForLan(router, () => active), false)
  assert.equal(router.currentRoute.value.name, 'Compose')
  assert.equal(router.guard, null)
  assert.equal(await leaveForLan(router, () => true), true)
  assert.equal(router.currentRoute.value.name, 'Settings')
  assert.equal(await leaveForLan(router, () => true), true)
})

test('successful redirection to a different destination does not approve takeover', async () => {
  const router = routerWithSave(async () => true)
  router.push = async () => { router.currentRoute.value = { name: 'PracticeLibrary' } }
  assert.equal(await leaveForLan(router, () => true), false)
})
