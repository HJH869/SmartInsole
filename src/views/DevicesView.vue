<script setup lang="ts">
import SideStatus from '../components/SideStatus.vue'
import type { Snapshot } from '../native'
import insole from '../assets/wear.png'
defineProps<{ snapshot: Snapshot }>()
</script>

<template>
  <div class="device-overview">
    <img :src="insole" alt="Smartsole 鞋垫与传感器模块试装示意" />
    <section aria-labelledby="device-title">
      <h2 id="device-title">鞋垫设备</h2>
      <SideStatus :snapshot="snapshot" detailed />
    </section>
  </div>
  <section class="device-guidance">
    <h2>连接准备</h2>
    <p>请先确认左右鞋垫的实物标识。连接顺序不能用来判断足侧。</p>
    <p>当前版本尚未开放设备接入，未启动采集。</p>
  </section>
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
img { width: 100%; border-radius: 16px; }
.device-overview section { border-left: 1px solid var(--line); padding-left: var(--gap); }
h2 { margin-bottom: 12px; }
.device-guidance { padding: var(--gap) 0; }
.device-guidance p { color: var(--muted); line-height: 1.9; }
</style>
