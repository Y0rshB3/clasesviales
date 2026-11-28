<script setup lang="ts">
import { computed } from 'vue'
import type { Block } from '@shared/types'
import { formatMinutes } from '@shared/time'
import { blockKinds } from '@/texts/es'

const props = defineProps<{ blocks: Block[]; target: number }>()
const planned = computed(() => props.blocks.reduce((a, b) => a + b.plannedMinutes, 0))
const scale = computed(() => Math.max(planned.value, props.target))
const status = computed(() => {
  const d = planned.value - props.target
  if (d === 0) return { cls: 'badge-ok', text: 'Cuadra justo' }
  if (d > 0) return { cls: 'badge-warn', text: `Sobran ${d} min de contenido` }
  return { cls: 'badge-blue', text: `Quedan ${-d} min libres` }
})
</script>

<template>
  <div class="timebar" data-testid="timebar">
    <div class="timebar-legend">
      <strong>Total planificado: {{ formatMinutes(planned) }} de {{ formatMinutes(target) }}</strong>
      <span class="badge" :class="status.cls">{{ status.text }}</span>
    </div>
    <div class="timebar-track" role="img" :aria-label="`Planificado ${planned} de ${target} minutos`">
      <div
        v-for="b in blocks"
        :key="b.id"
        class="timebar-seg"
        :class="`k-${b.kind}`"
        :style="{ width: `${(b.plannedMinutes / scale) * 100}%` }"
        :title="`${b.title} · ${b.plannedMinutes} min (${blockKinds[b.kind]})`"
      />
    </div>
  </div>
</template>
