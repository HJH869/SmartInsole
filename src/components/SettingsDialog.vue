<script setup lang="ts">
import { ref } from 'vue'
import { Monitor, Moon, Sun, X } from '@lucide/vue'
import { errorMessage, saveSettings, type Appearance, type Settings, type Snapshot } from '../native'

const props = defineProps<{ snapshot: Snapshot }>()
const emit = defineEmits<{ saved: [settings: Settings] }>()
const options = [
  { value: 'light', name: '浅色', icon: Sun },
  { value: 'dark', name: '深色', icon: Moon },
  { value: 'system', name: '跟随系统', icon: Monitor },
] as const

const dialog = ref<HTMLDialogElement>()
const draft = ref<Appearance>('system')
const pending = ref(false)
const problem = ref('')

function open() {
  draft.value = props.snapshot.settings.appearance
  problem.value = ''
  dialog.value?.showModal()
}
function cancel() {
  if (!pending.value) dialog.value?.close()
}
async function save() {
  if (pending.value) return
  pending.value = true
  problem.value = ''
  try {
    emit('saved', await saveSettings({ appearance: draft.value }))
    dialog.value?.close()
  } catch (error) {
    problem.value = errorMessage(error)
  } finally {
    pending.value = false
  }
}
defineExpose({ open })
</script>

<template>
  <dialog ref="dialog" aria-labelledby="settings-title" @cancel.prevent="cancel">
    <form @submit.prevent="save">
      <header class="row">
        <h2 id="settings-title">设置</h2>
        <button type="button" class="icon-button" aria-label="关闭设置" :disabled="pending" @click="cancel">
          <X aria-hidden="true" />
        </button>
      </header>
      <fieldset :disabled="pending">
        <legend>外观</legend>
        <div class="options">
          <label v-for="item in options" :key="item.value">
            <component :is="item.icon" aria-hidden="true" />
            <span>{{ item.name }}</span>
            <input v-model="draft" type="radio" name="appearance" :value="item.value" />
          </label>
        </div>
      </fieldset>
      <p class="hint">保存后立即应用。选择「跟随系统」可恢复默认外观。</p>
      <p v-if="problem" class="warning" role="alert">{{ problem }}</p>
      <footer>
        <small>Smartsole {{ snapshot.version }}</small>
        <button type="button" class="secondary" :disabled="pending" @click="cancel">取消</button>
        <button class="primary" :disabled="pending">{{ pending ? '保存中…' : '保存' }}</button>
      </footer>
    </form>
  </dialog>
</template>

<style scoped>
dialog { width: min(480px, 92vw); }
fieldset { margin: 24px 0 12px; padding: 0; border: none; }
legend { padding: 0 0 12px; font-weight: 600; }
.options { display: grid; grid-template-columns: repeat(3, 1fr); gap: 12px; }
label {
  display: grid;
  justify-items: center;
  gap: 10px;
  padding: 18px 4px 14px;
  border: 1px solid var(--line);
  border-radius: 13px;
  cursor: pointer;
}
label:has(:checked) {
  border-color: var(--accent);
  background: var(--tint);
  color: var(--accent);
}
label:has(:focus-visible) { outline: 2px solid var(--accent); outline-offset: 2px; }
input { width: 16px; height: 16px; margin: 0; accent-color: var(--accent); }
small { color: var(--muted); margin-right: auto; }
</style>
