<script setup lang="ts">
import { sides, type Snapshot } from '../native'
import type { Link, Side } from '../ble'
const props = defineProps<{ snapshot: Snapshot; detailed?: boolean; diagnosing?: boolean; links?: Link[] }>()
function diagnostic(side: Side) {
  const link = props.links?.find((item) => item.side === side)
  if (link) return link.device.id.slice(0, 8) + (link.recording ? ' · 留样中' : ' · 待核验')
  return props.diagnosing ? '未核验' : '未连接'
}
</script>

<template>
  <div v-for="side in sides" :key="side.id" class="row side-row">
    <div class="inline">
      <span class="side-badge" :class="side.id">{{ side.short }}</span>
      <span>{{ side.label }}{{ detailed ? '鞋垫' : '' }}</span>
    </div>
    <span v-if="snapshot.connectedSides.includes(side.id)" class="inline">
      <span class="dot connected"></span>已连接
    </span>
    <span v-else class="inline muted"><span class="dot"></span>{{ diagnostic(side.id) }}</span>
  </div>
</template>

<style scoped>
.side-row { padding-block: clamp(10px, 1.6vh, 16px); }
.side-row + .side-row { border-top: 1px solid var(--line); }
</style>
