<script setup lang="ts">
import SideStatus from '../components/SideStatus.vue'
import SerialPanel from '../components/SerialPanel.vue'
import type { Snapshot } from '../native'
import type { SerialStatus } from '../serial'
import insole from '../assets/wear.png'
defineProps<{ snapshot: Snapshot; serial: SerialStatus | null | undefined }>()
</script>

<template>
  <div class="device-overview">
    <img :src="insole" alt="Smartsole 鞋垫与传感器模块试装示意" />
    <section aria-labelledby="device-title">
      <h2 id="device-title">鞋垫设备</h2>
      <SideStatus :snapshot="snapshot" :diagnosing="serial?.phase === 'connected'" detailed />
    </section>
  </div>
  <SerialPanel :status="serial" />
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
</style>
