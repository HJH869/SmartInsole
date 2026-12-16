<script setup lang="ts">
import { sides, type Snapshot } from '../native'
defineProps<{ snapshot: Snapshot; detailed?: boolean; diagnosing?: boolean }>()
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
    <span v-else class="inline muted"><span class="dot"></span>{{ diagnosing ? '未分配' : '未连接' }}</span>
  </div>
</template>

<style scoped>
.side-row { padding-block: clamp(10px, 1.6vh, 16px); }
.side-row + .side-row { border-top: 1px solid var(--line); }
</style>
