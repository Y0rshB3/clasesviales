<script setup lang="ts">
// Duración de una clase: opciones rápidas o «Otra duración» en horas y minutos.
// Se eligen con listas (sin escribir), así no hay valores a medio escribir.
import { computed, ref, watch } from 'vue'
import { CLASS_MIN_MINUTES, classMinutes, formatMinutes, toHoursMinutes } from '@shared/time'

const props = withDefaults(defineProps<{ modelValue: number; presets?: number[] }>(), { presets: () => [60, 90, 120] })
const emit = defineEmits<{ 'update:modelValue': [minutes: number] }>()

const custom = ref(!props.presets.includes(props.modelValue))
const hours = ref(toHoursMinutes(props.modelValue).h)
const minutes = ref(toHoursMinutes(props.modelValue).m)

watch(
  () => props.modelValue,
  (v) => {
    ;({ h: hours.value, m: minutes.value } = toHoursMinutes(v))
    if (!props.presets.includes(v)) custom.value = true
  },
)

const hourOptions = Array.from({ length: 7 }, (_, i) => i)
// Cada 5 minutos; si la clase tenía otro valor (por ejemplo 52), también aparece.
const minuteOptions = computed(() => {
  const list = Array.from({ length: 12 }, (_, i) => i * 5)
  if (!list.includes(minutes.value)) list.push(minutes.value)
  return list.sort((a, b) => a - b)
})

function pick(m: number) {
  custom.value = false
  emit('update:modelValue', m)
}

function changeCustom() {
  const total = classMinutes(hours.value, minutes.value)
  ;({ h: hours.value, m: minutes.value } = toHoursMinutes(total))
  emit('update:modelValue', total)
}
</script>

<template>
  <div class="duration">
    <div class="chips">
      <button
        v-for="m in presets"
        :key="m"
        type="button"
        class="chip"
        :aria-pressed="!custom && modelValue === m"
        :data-testid="`duration-${m}`"
        @click="pick(m)"
      >
        {{ formatMinutes(m) }}
      </button>
      <button type="button" class="chip" :aria-pressed="custom" data-testid="duration-other" @click="custom = true">Otra duración</button>
    </div>
    <div v-if="custom" class="row duration-custom">
      <select v-model.number="hours" class="select" aria-label="Horas" data-testid="duration-hours" @change="changeCustom">
        <option v-for="h in hourOptions" :key="h" :value="h">{{ h }}</option>
      </select>
      <span>h</span>
      <select v-model.number="minutes" class="select" aria-label="Minutos" data-testid="duration-minutes" @change="changeCustom">
        <option v-for="m in minuteOptions" :key="m" :value="m">{{ String(m).padStart(2, '0') }}</option>
      </select>
      <span>min</span>
      <span class="subtle">= {{ formatMinutes(modelValue) }}<template v-if="modelValue === CLASS_MIN_MINUTES"> (mínimo)</template></span>
    </div>
  </div>
</template>

<style scoped>
.duration {
  display: grid;
  gap: 10px;
}
.duration-custom {
  gap: 8px;
  flex-wrap: wrap;
}
.duration-custom .select {
  width: auto;
  min-width: 76px;
}
</style>
