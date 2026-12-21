<script setup lang="ts">
import SideStatus from '../components/SideStatus.vue'
import SerialPanel from '../components/SerialPanel.vue'
import BlePanel from '../components/BlePanel.vue'
import type { Snapshot } from '../native'
import type { SerialStatus } from '../serial'
import type { Overview, Transport } from '../ble'
import insole from '../assets/wear.png'
defineProps<{
  snapshot: Snapshot
  serial: SerialStatus | null | undefined
  ble: Overview | undefined
  transport: Transport
  diagnosing: boolean
}>()
</script>

<template>
  <div class="device-overview" :class="{ compact: diagnosing || (transport === 'ble' && ble?.links.length) }">
    <img :src="insole" alt="Smartsole 鞋垫与传感器模块试装示意" />
    <section aria-labelledby="device-title">
      <h2 id="device-title">鞋垫设备</h2>
      <SideStatus :snapshot="snapshot" :diagnosing="diagnosing" :links="ble?.links ?? []"
        :serial="transport === 'serial' ? serial : null" detailed />
    </section>
  </div>
  <SerialPanel v-if="transport === 'serial'" :status="serial" :directory="ble?.directory ?? ''" />
  <BlePanel v-else-if="ble" :overview="ble" />
  <p v-else role="status">正在读取蓝牙状态…</p>
</template>

<style scoped>
.device-overview {
  display: grid;
  grid-template-columns: 1.14fr 1fr;
  align-items: center;
  gap: var(--gap);
  padding-block: var(--gap);
  border-bottom: 1px solid var(--line);
}
img { width: 100%; height: clamp(135px, 24vh, 250px); object-fit: contain; border-radius: 16px; background: #f1f4f7; }
.device-overview section { border-left: 1px solid var(--line); padding-left: var(--gap); }
h2 { margin-bottom: 12px; }
.compact { padding-block: 10px; }
.compact img { height: 132px; }
.compact h2 { font-size: 1rem; margin-bottom: 0; }
</style>
