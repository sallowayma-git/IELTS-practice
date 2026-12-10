<template>
  <dialog ref="dialog" class="dialog dialog-lg subscription-dialog" aria-labelledby="subscription-title" @cancel.prevent="$emit('close')">
    <header class="dialog-header subscription-header">
      <h3 id="subscription-title">{{ t('settings.provider-sign-in') }}</h3>
      <button type="button" class="btn btn-ghost btn-sm" :aria-label="t('subscriptions.close-provider-sign-in')" @click="$emit('close')">{{ t('settings.close') }}</button>
    </header>
    <div class="dialog-body subscription-body">
      <p v-if="error" class="inline-message inline-message-error" role="alert">
        {{ resolveApiErrorMessage(error) }}
        <button v-if="suggestsApiKey(error)" type="button" class="btn btn-link btn-sm" @click="$emit('api-key')">{{ t('shell.use-api-key-configuration') }}</button>
      </p>
      <p v-if="pending && !plugins.length" class="section-meta" role="status">{{ t('subscriptions.loading-providers') }}</p>
      <p v-if="accountListError" class="inline-message inline-message-error" role="alert">
        {{ accountListError }}
        <button type="button" class="btn btn-link btn-sm" :disabled="pending || !!ticket" @click="retryAccounts">{{ t('subscriptions.reload-accounts') }}</button>
      </p>

      <section v-for="plugin in plugins" :key="plugin.id" class="card subscription-card">
        <div class="subscription-card-title">
          <strong>{{ plugin.display_name }}</strong>
          <span v-if="plugin.experimental" class="subscription-chip tag tag-warning">{{ t('subscriptions.experimental') }}</span>
        </div>
        <div v-if="risk?.id === plugin.id" class="subscription-flow">
          <p class="inline-message inline-message-warning">{{ t('subscriptions.this-integration-is-unofficial-the-provider-may') }}</p>
          <div class="subscription-actions">
            <button type="button" class="btn btn-secondary" @click="risk = null">{{ t('settings.cancel') }}</button>
            <button type="button" class="btn btn-primary" @click="acceptRisk(plugin)">{{ t('subscriptions.accept-and-continue') }}</button>
          </div>
        </div>
        <div v-else-if="activePlugin?.id === plugin.id && !ticket" class="subscription-actions">
          <button v-if="plugin.login_methods.includes('browser')" type="button" class="btn btn-primary" :disabled="pending" @click="begin('browser')">{{ t('subscriptions.sign-in-with-browser') }}</button>
          <button v-if="plugin.login_methods.includes('device_code')" type="button" class="btn btn-secondary" :disabled="pending" @click="begin('device_code')">{{ t('subscriptions.sign-in-with-device-code') }}</button>
          <button v-if="loginAccountId" type="button" class="btn btn-link" :disabled="pending" @click="resetLoginChoice">{{ t('subscriptions.back') }}</button>
        </div>
        <div v-else-if="ticket && activePlugin?.id === plugin.id" class="subscription-flow" aria-live="polite">
          <template v-if="ticket.user_code">
            <p>{{ t('subscriptions.enter-this-device-code-to-sign-in') }}</p>
            <output class="subscription-device-code">{{ ticket.user_code }}</output>
            <p class="t-small">{{ t('subscriptions.time-remaining') }} {{ countdown }}</p>
            <div class="subscription-actions">
              <button type="button" class="btn btn-primary" :disabled="pending" @click="openVerification">{{ t('subscriptions.open-verification-page') }}</button>
              <button type="button" class="btn btn-secondary" @click="copy(ticket.user_code)">{{ t('subscriptions.copy-device-code') }}</button>
            </div>
          </template>
          <template v-else>
            <p class="section-meta">{{ t('subscriptions.sign-in-page-opened-in-your-browser') }}</p>
            <button type="button" class="btn btn-secondary" @click="copy(ticket.url)">{{ t('subscriptions.copy-link') }}</button>
            <form v-if="ticket.callback_blocked" class="subscription-flow" @submit.prevent="submitCallback">
              <label class="field">
                <span class="field-label">{{ t('subscriptions.paste-the-callback-url') }}</span>
                <input v-model="callback" class="input" type="text" autocomplete="off" placeholder="http://localhost:1455/auth/callback…" required />
              </label>
              <button type="submit" class="btn btn-primary" :disabled="pending">{{ t('subscriptions.submit-callback') }}</button>
            </form>
          </template>
          <button type="button" class="btn btn-link btn-sm" @click="cancel">{{ t('subscriptions.cancel-sign-in') }}</button>
        </div>
        <button v-else type="button" class="btn btn-secondary" :disabled="pending || !!ticket" @click="choose(plugin)">{{ t('subscriptions.sign-in') }}</button>
      </section>

      <section v-for="account in accounts" :key="account.id" class="card subscription-card" :data-subscription-account="account.status">
        <div class="subscription-card-title">
          <strong>{{ account.email || t('subscriptions.chatgpt-account') }}</strong>
          <span v-if="account.plan" class="subscription-chip tag tag-info">{{ account.plan }}</span>
          <span class="subscription-chip tag" :class="accountWarning(account) ? 'tag-warning' : 'tag-success'">{{ accountStatus(account) }}</span>
          <span v-if="configFor(account)?.is_default" class="subscription-chip tag tag-accent">{{ t('settings.default') }}</span>
        </div>
        <p class="t-small"><span v-if="configFor(account)">{{ configFor(account).default_model }} · </span>{{ t('subscriptions.this-subscription-does-not-support-temperature') }}</p>
        <p v-if="accountError[account.id]" class="inline-message inline-message-error" role="alert">{{ resolveApiErrorMessage(accountError[account.id]) }}</p>
        <p v-if="testedAccount === account.id" class="t-small" role="status">{{ t('subscriptions.connection-test-passed') }}</p>
        <div class="subscription-actions">
          <button type="button" class="btn btn-secondary btn-sm" :disabled="pending || !!ticket || configFor(account)?.is_default || !configFor(account)?.is_enabled" @click="setDefault(account)">{{ t('subscriptions.set-as-default') }}</button>
          <button type="button" class="btn btn-secondary btn-sm" :disabled="pending || !!ticket" @click="showModels(account)">{{ t('subscriptions.choose-model') }}</button>
          <button type="button" class="btn btn-secondary btn-sm" :disabled="pending || !!ticket" @click="test(account)">{{ t('settings.test') }}</button>
          <button type="button" class="btn btn-secondary btn-sm" :disabled="pending || !!ticket" @click="relogin(account)">{{ t('subscriptions.sign-in-again') }}</button>
          <button type="button" class="btn btn-danger-ghost btn-sm" :disabled="pending || !!ticket" @click="remove(account)">{{ t('subscriptions.sign-out') }}</button>
          <button v-if="accountWarning(account) || suggestsApiKey(accountError[account.id])" type="button" class="btn btn-link btn-sm" @click="$emit('api-key')">{{ t('shell.use-api-key-configuration') }}</button>
        </div>
        <div v-if="modelAccount === account.id" class="subscription-actions">
          <label class="field subscription-model">
            <span class="field-label">{{ t('settings.default-model') }}</span>
            <select v-model="selectedModel" class="select">
              <option v-for="model in models" :key="model.id" :value="model.id">{{ model.display_name }}</option>
            </select>
          </label>
          <button type="button" class="btn btn-primary btn-sm" :disabled="pending || !!ticket || !selectedModel" @click="saveModel(account)">{{ t('subscriptions.save-model') }}</button>
          <button type="button" class="btn btn-secondary btn-sm" :disabled="pending || !!ticket" @click="showModels(account, true)">{{ t('subscriptions.refresh-models') }}</button>
        </div>
      </section>
      <p v-if="notice" class="t-small" role="status">{{ notice }}</p>
    </div>
    <footer class="dialog-footer">
      <button type="button" class="btn btn-link" @click="$emit('api-key')">{{ t('subscriptions.subscription-unavailable-use-api-key-configuration') }}</button>
    </footer>
  </dialog>
</template>

<script>
// Login tickets outlive the dialog while IPC is in flight.
let loginTransition = Promise.resolve()

function runLoginTransition(operation) {
  const transition = loginTransition.then(operation)
  loginTransition = transition.catch(() => {})
  return transition
}
</script>

<script setup>
import { t } from '@/i18n/index.js'
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { configs, resolveApiErrorMessage } from '@/api/client.js'
import { subscriptions } from '@/api/settings-repository.js'
import { suggestsApiKey } from '@/utils/api-key-recovery.js'
import { createRequestGate } from '@/utils/request-gate.js'

const props = defineProps({ configs: { type: Array, default: () => [] } })
const emit = defineEmits(['close', 'api-key', 'changed'])
const dialog = ref(null)
const plugins = ref([])
const accounts = ref([])
const activePlugin = ref(null)
const loginAccountId = ref()
const risk = ref(null)
const confirmed = new Set()
const error = ref(null)
const accountListError = ref('')
const accountError = ref({})
const notice = ref('')
const pendingActions = ref(0)
const pending = computed(() => pendingActions.value > 0)
const accountRequestGate = createRequestGate()
const ticket = ref(null)
const callback = ref('')
const modelAccount = ref(null)
const models = ref([])
const selectedModel = ref('')
const testedAccount = ref(null)
const now = ref(Math.floor(Date.now() / 1000))
let alive = true
let timer
let clock

const countdown = computed(() => {
  const seconds = Math.max(0, (ticket.value?.expires_at ?? now.value) - now.value)
  return Math.floor(seconds / 60) + ':' + String(seconds % 60).padStart(2, '0')
})

function configFor(account) {
  return props.configs.find((config) => config.id === account.id)
}

function accountWarning(account) {
  return account.status === 'needs_relogin' || account.quota_exhausted
    || accountError.value[account.id]?.code === 'ai.subscription.quota_exhausted'
    || accountError.value[account.id]?.code === 'ai.subscription.needs_relogin'
}

function accountStatus(account) {
  if (account.status === 'needs_relogin' || accountError.value[account.id]?.code === 'ai.subscription.needs_relogin') {
    return t('settings.sign-in-again')
  }
  return accountWarning(account) ? t('subscriptions.quota-exhausted') : t('subscriptions.connected')
}

async function action(operation, account = null) {
  pendingActions.value++
  error.value = null
  if (account) accountError.value[account.id] = null
  try {
    return await operation()
  } catch (failure) {
    if (!alive) return
    if (account) accountError.value[account.id] = failure
    else error.value = failure
  } finally {
    pendingActions.value--
  }
}

async function refreshAccounts() {
  if (!alive) return
  const requestId = accountRequestGate.begin()
  accountListError.value = ''
  try {
    const saved = await subscriptions.listAccounts()
    if (accountRequestGate.isCurrent(requestId)) accounts.value = saved
  } catch (failure) {
    if (accountRequestGate.isCurrent(requestId)) accountListError.value = failure?.message || t('subscriptions.could-not-read-subscription-accounts')
  } finally {
    if (accountRequestGate.isCurrent(requestId)) emit('changed')
  }
}

function retryAccounts() {
  if (pending.value || ticket.value) return
  return action(refreshAccounts)
}

function choose(plugin, accountId) {
  error.value = null
  if (plugin.experimental && !plugin.risk_confirmed && !confirmed.has(plugin.id)) {
    risk.value = { id: plugin.id, accountId }
    return
  }
  loginAccountId.value = accountId
  activePlugin.value = plugin
}

function acceptRisk(plugin) {
  confirmed.add(plugin.id)
  loginAccountId.value = risk.value.accountId
  activePlugin.value = plugin
  risk.value = null
}

function relogin(account) {
  const plugin = plugins.value.find((item) => item.id === account.plugin_id)
  if (plugin) choose(plugin, account.id)
}

function resetLoginChoice() {
  activePlugin.value = null
  loginAccountId.value = undefined
  error.value = null
}

async function begin(method) {
  const plugin = activePlugin.value
  const accountId = loginAccountId.value
  await action(() => runLoginTransition(async () => {
    if (!alive) return
    const started = await subscriptions.beginLogin(plugin.id, method, confirmed.has(plugin.id), accountId)
    if (!alive) {
      await subscriptions.cancelLogin(started.id)
      return
    }
    callback.value = ''
    ticket.value = started
    now.value = Math.floor(Date.now() / 1000)
    schedulePoll()
  }))
}

function schedulePoll() {
  clearTimeout(timer)
  timer = setTimeout(poll, 1500)
}

async function poll() {
  const id = ticket.value?.id
  if (!id) return
  let status
  try {
    status = await subscriptions.loginStatus(id)
  } catch (failure) {
    if (!alive || ticket.value?.id !== id) return
    error.value = failure
    void cancel()
    return
  }
  if (!alive || ticket.value?.id !== id) return
  if (status.status === 'waiting') {
    schedulePoll()
    return
  }
  ticket.value = null
  if (status.status === 'failed') error.value = status.error
  if (status.status === 'done') {
    resetLoginChoice()
    const account = status.account
    delete accountError.value[account.id]
    if (testedAccount.value === account.id) testedAccount.value = null
    const index = accounts.value.findIndex(({ id }) => id === account.id)
    if (index >= 0) accounts.value[index] = account
    else accounts.value.push(account)
    await action(refreshAccounts)
  }
}

async function cancel() {
  clearTimeout(timer)
  const id = ticket.value?.id
  if (!id) return
  ticket.value = null
  pendingActions.value++
  try {
    await runLoginTransition(() => subscriptions.cancelLogin(id)).catch(() => {})
  } finally {
    pendingActions.value--
  }
}

function submitCallback() {
  return action(() => subscriptions.submitCallback(ticket.value.id, callback.value.trim()))
}

function openVerification() {
  return action(() => subscriptions.loginStatus(ticket.value.id, true))
}

async function copy(text) {
  try {
    await navigator.clipboard.writeText(text)
    notice.value = t('subscriptions.copied')
  } catch {
    notice.value = t('subscriptions.copy-failed-copy-the-text-manually')
  }
}

function setDefault(account) {
  return action(async () => {
    await configs.update(account.id, { is_default: true })
    if (alive) emit('changed')
  }, account)
}

function test(account) {
  testedAccount.value = null
  return action(async () => {
    await subscriptions.test(account.id)
    testedAccount.value = account.id
    await refreshAccounts()
  }, account)
}

function remove(account) {
  return action(async () => {
    await subscriptions.removeAccount(account.id)
    accounts.value = accounts.value.filter(({ id }) => id !== account.id)
    if (loginAccountId.value === account.id) resetLoginChoice()
    if (risk.value?.accountId === account.id) risk.value = null
    if (testedAccount.value === account.id) testedAccount.value = null
    if (modelAccount.value === account.id) modelAccount.value = null
    await refreshAccounts()
  }, account)
}

function showModels(account, refresh = false) {
  return action(async () => {
    models.value = await subscriptions.listModels(account.id, refresh)
    modelAccount.value = account.id
    const current = configFor(account)?.default_model
    selectedModel.value = models.value.some((model) => model.id === current) ? current : models.value[0]?.id ?? ''
  }, account)
}

function saveModel(account) {
  return action(async () => {
    await configs.update(account.id, { default_model: selectedModel.value })
    modelAccount.value = null
    if (alive) emit('changed')
  }, account)
}

onMounted(() => {
  dialog.value.showModal()
  clock = setInterval(() => { now.value = Math.floor(Date.now() / 1000) }, 1000)
  void action(async () => {
    const [pluginLoad] = await Promise.allSettled([
      subscriptions.listPlugins().then((manifest) => { if (alive) plugins.value = manifest }),
      refreshAccounts()
    ])
    if (pluginLoad.status === 'rejected') throw pluginLoad.reason
  })
})

onBeforeUnmount(() => {
  alive = false
  accountRequestGate.invalidate()
  clearInterval(clock)
  dialog.value?.close()
  void cancel()
})
</script>

<style scoped>
.subscription-dialog {
  border-radius: var(--anth-space-3);
  animation: none;
  transition: none;
  background: var(--anth-surface-raised);
}
.subscription-dialog::backdrop { background: var(--anth-scrim); }
.subscription-header, .subscription-card-title, .subscription-actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--anth-space-2);
}
.subscription-header { justify-content: space-between; }
.subscription-body, .subscription-card, .subscription-flow {
  display: grid;
  gap: var(--anth-space-3);
}
.subscription-card { border-radius: var(--anth-space-3); }
.subscription-chip { border-radius: 999px; }
.subscription-device-code {
  font: var(--anth-weight-semibold) var(--anth-text-stat-size) / var(--anth-text-stat-line) var(--anth-font-mono);
  letter-spacing: .08em;
}
.subscription-model { min-width: 12rem; }
</style>
