<script setup lang="ts">
import { ref, shallowRef } from 'vue'
import { X } from '@lucide/vue'
import { errorMessage } from '../native'
import { inspectSerialText, type SerialSummary } from '../serial'
import SerialReadings from './SerialReadings.vue'

const dialog = ref<HTMLDialogElement>()
const input = ref('')
const result = shallowRef<SerialSummary>()
const problem = ref('')
const pending = ref(false)
let revision = 0
function invalidate() {
  revision++
  result.value = undefined
  problem.value = ''
}
async function inspect() {
  const sent = revision
  pending.value = true
  try {
    const response = await inspectSerialText(input.value)
    if (sent === revision) result.value = response
  } catch (error) {
    if (sent === revision) problem.value = errorMessage(error)
  } finally {
    pending.value = false
  }
}
</script>

<template>
  <button type="button" class="link" aria-haspopup="dialog" @click="dialog?.showModal()">核对串口文本</button>
  <dialog ref="dialog" aria-labelledby="inspect-title" @close="input = ''; invalidate()">
    <header class="row">
      <h2 id="inspect-title">离线文本核对</h2>
      <button class="icon-button" aria-label="关闭文本核对" @click="dialog?.close()"><X aria-hidden="true" /></button>
    </header>
    <p class="hint">仅在本机检查 RF-BM-2642 的 14 字段文本。不会发送命令、写入留样或确认实物。</p>
    <textarea v-model="input" aria-label="串口原文" spellcheck="false" rows="4" autofocus
      placeholder="粘贴 L 或 R 开头的完整数据行，每行一条" @input="invalidate"></textarea>
    <div class="row">
      <span class="hint">编辑器换行按 CRLF 处理，每次最多 64 KiB。</span>
      <button class="primary" :disabled="!input.trim() || pending" @click="inspect">核对文本</button>
    </div>
    <p v-if="problem" class="warning" role="alert">{{ problem }}</p>
    <SerialReadings v-if="result" :summary="result" offline />
  </dialog>
</template>

<style scoped>
dialog { width: min(960px, 94vw); max-height: 94vh; }
header { margin-bottom: 10px; }
textarea { font-family: Consolas, monospace; font-size: .9rem; resize: vertical; margin: 12px 0; }
</style>
