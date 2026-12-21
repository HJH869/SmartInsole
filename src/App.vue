<script setup lang="ts">
import { computed, onMounted, ref, shallowRef, watch, watchEffect } from 'vue'
import { Activity, Box, Clock, Footprints, Power, Settings as Gear, SlidersHorizontal } from '@lucide/vue'
import { closeWindow, errorMessage, getSnapshot, type Settings, type Snapshot } from './native'
import { isSampling, useSerial } from './serial'
import { active, scanning, useBle, type Transport } from './ble'
import MonitorView from './views/MonitorView.vue'
import DevicesView from './views/DevicesView.vue'
import SerialReadings from './components/SerialReadings.vue'
import SettingsDialog from './components/SettingsDialog.vue'
import logoLight from './assets/Smartsole-light.svg'
import logoDark from './assets/Smartsole-dark.svg'

const workspaces = {
  monitor: { title: '实时监测', icon: Activity },
  gait: { title: '步态分析', icon: Footprints },
  imu: { title: 'IMU 姿态', icon: Box },
  history: { title: '历史记录', icon: Clock },
  devices: { title: '设备管理', icon: SlidersHorizontal },
}
const empty = {
  gait: ['暂无步态数据', '分析步态周期需要连续、有效的足底压力记录。'],
  imu: ['等待惯性数据', '连接鞋垫并完成静止校准后，才能估计足部相对姿态。'],
  history: ['暂无实验记录', '保存的试次会按日期排列，断开设备后也可查看。'],
} as const

const current = ref<keyof typeof workspaces>('monitor')
const page = computed(() => workspaces[current.value])
const snapshot = shallowRef<Snapshot>()
const preferences = ref<InstanceType<typeof SettingsDialog>>()
const problem = ref('')
const basicGraphics = ref(false)
const { state: serial, problem: serialError, subscribe: refreshSerial } = useSerial()
const { state: ble, problem: bleError, subscribe: refreshBle } = useBle()
const transport = ref<Transport>('serial')
const openLinks = computed(() => ble.value?.links.filter(active) ?? [])
const sampling = computed(() => openLinks.value.some((s) => s.recording || s.saving))
const serialSampling = computed(() => isSampling(serial.value))
const diagnosing = computed(() => serial.value?.phase === 'connected' || openLinks.value.length > 0)
function showBluetooth() {
  transport.value = 'ble'
  current.value = 'devices'
}
function showSerial() {
  transport.value = 'serial'
  current.value = 'devices'
}
watch(() => serial.value?.sample.closeBlocked, (blocked) => { if (blocked) showSerial() })
watch(serial, () => {
  if (serialSampling.value) showSerial()
}, { once: true })
watch(() => ble.value?.closeBlocked, (blocked) => { if (blocked) showBluetooth() })
watch(ble, () => {
  if (!serialSampling.value && (openLinks.value.length || scanning(ble.value))) showBluetooth()
}, { once: true })
const connection = computed(() => {
  if (serialError.value || bleError.value) return '设备状态未知'
  if (serialSampling.value) return serial.value?.sample.saving ? '串口文件处理中' : '串口留样中'
  if (sampling.value) return '蓝牙留样中'
  if (openLinks.value.length) return '蓝牙诊断 · ' + openLinks.value.length + ' 路'
  if (serial.value?.phase === 'connected') return '串口已打开'
  if (serial.value?.phase === 'closing') return '正在断开串口'
  if (serial.value?.phase === 'opening') return '正在连接串口'
  const sides = snapshot.value?.connectedSides
  if (!sides?.length) return '未连接设备'
  if (sides.length === 2) return '双脚已连接'
  return sides[0] === 'left' ? '左脚已连接' : '右脚已连接'
})

async function load() {
  problem.value = ''
  try {
    snapshot.value = await getSnapshot()
    basicGraphics.value = snapshot.value.basicGraphics || !canRender3D()
  } catch (error) {
    problem.value = errorMessage(error)
  }
}

function canRender3D() {
  try {
    const gl = document.createElement('canvas').getContext('webgl2', { failIfMajorPerformanceCaveat: true })
    if (!gl) return false
    gl.getExtension('WEBGL_lose_context')?.loseContext()
    return true
  } catch {
    return false
  }
}

function saved(settings: Settings) {
  if (snapshot.value) snapshot.value = { ...snapshot.value, settings, settingsUnreadable: false }
}

async function exit() {
  try {
    await closeWindow()
  } catch (error) {
    problem.value = errorMessage(error)
  }
}

watchEffect(() => {
  document.documentElement.dataset.appearance = snapshot.value?.settings.appearance ?? 'system'
})
onMounted(load)
</script>

<template>
  <div
    v-if="snapshot"
    class="workbench"
    :data-instance="snapshot.instance"
    :data-version="snapshot.version"
    :data-pid="snapshot.pid"
  >
    <aside>
      <div class="brand">
        <img :src="logoLight" class="brand-light" alt="Smartsole" />
        <img :src="logoDark" class="brand-dark" alt="Smartsole" />
      </div>
      <nav aria-label="工作区">
        <button
          v-for="(item, id) in workspaces"
          :key="id"
          :aria-current="id === current ? 'page' : undefined"
          @click="current = id"
        >
          <component :is="item.icon" aria-hidden="true" />{{ item.title }}
        </button>
      </nav>
      <div class="sidebar-footer">
        <p v-if="basicGraphics" class="hint graphics" role="status" aria-label="图形模式">
          基础图形模式 · 三维已停用
        </p>
        <div role="status" aria-label="设备连接状态">
          <span class="dot" :class="{ connected: snapshot.connectedSides.length, diagnosing }"></span>{{ connection }}
        </div>
        <div class="tools">
          <button aria-haspopup="dialog" @click="preferences?.open()">
            <Gear aria-hidden="true" />设置
          </button>
          <button class="icon-button" aria-label="退出 Smartsole" title="退出 Smartsole" @click="exit">
            <Power aria-hidden="true" />
          </button>
        </div>
      </div>
    </aside>
    <main :key="current" :aria-label="page.title">
      <header class="page-heading">
        <div>
          <h1>{{ page.title }}</h1>
          <p role="status" aria-label="采集进度">
            {{ snapshot.trialId ? '当前试次 ' + snapshot.trialId : '尚未开始采集' }}
          </p>
        </div>
        <button v-if="current === 'monitor'" class="primary" @click="current = 'devices'">
          <SlidersHorizontal aria-hidden="true" />查看设备
        </button>
        <div v-if="current === 'devices'" role="group" aria-label="连接方式" class="segments">
          <button :aria-pressed="transport === 'serial'" @click="transport = 'serial'">串口</button>
          <button :aria-pressed="transport === 'ble'" @click="transport = 'ble'">蓝牙</button>
        </div>
      </header>
      <p v-if="snapshot.settingsUnreadable" class="warning" role="alert">
        外观偏好无法读取，已暂时跟随系统。可在设置中重新选择并保存。
      </p>
      <p v-if="problem" class="warning" role="alert">{{ problem }}</p>
      <div v-if="serialError" class="row warning" role="alert">
        {{ serialError }}<button class="link" @click="refreshSerial">重新读取串口状态</button>
      </div>
      <div v-if="bleError" class="row warning" role="alert">
        {{ bleError }}<button class="link" @click="refreshBle">重新读取蓝牙状态</button>
      </div>
      <div v-if="ble?.closeBlocked || serial?.sample.closeBlocked" class="warning" role="alert">
        正在留样或校验文件，请先停止并保存，待结果出现后再退出。
      </div>
      <div v-if="serialSampling && (current !== 'devices' || transport !== 'serial')" class="row return-to-sample">
        <span>串口诊断留样中 · 未创建正式试次</span>
        <button class="link" @click="showSerial">返回串口留样</button>
      </div>
      <div v-if="sampling && (current !== 'devices' || transport !== 'ble')" class="row return-to-sample">
        <span>蓝牙诊断留样中 · 未创建正式试次</span>
        <button class="link" @click="showBluetooth">返回留样</button>
      </div>
      <SerialReadings v-if="current === 'monitor' && serial?.phase === 'connected' && serial.readings"
        :summary="serial.readings" />
      <MonitorView v-else-if="current === 'monitor'" :snapshot="snapshot" :diagnosing="diagnosing" />
      <DevicesView v-else-if="current === 'devices'" :snapshot="snapshot" :serial="serial"
        :transport="transport" :ble="ble" :diagnosing="diagnosing" />
      <section v-else class="empty-state">
        <component :is="page.icon" aria-hidden="true" />
        <h2>{{ empty[current][0] }}</h2>
        <p>{{ empty[current][1] }}</p>
        <button class="secondary" @click="current = current === 'history' ? 'monitor' : 'devices'">
          {{ current === 'history' ? '返回实时监测' : '查看设备' }}
        </button>
      </section>
    </main>
    <SettingsDialog ref="preferences" :snapshot="snapshot" @saved="saved" />
  </div>
  <div v-else class="empty-state startup">
    <h1>Smartsole</h1>
    <p role="status">{{ problem || '正在打开工作台…' }}</p>
    <button v-if="problem" class="primary" @click="load">重试</button>
  </div>
</template>
