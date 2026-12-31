<script setup lang="ts">
import { useMessage } from 'naive-ui'
import { onBeforeUnmount, onMounted, ref } from 'vue'

import { readerApi } from '../../api/archive'
import ReadingIconButton from '../ReadingIconButton.vue'

const props = defineProps<{ paperId: string }>()
const viewed = ref<boolean>()
const saving = ref(false)
const message = useMessage()
let active = true

async function setViewed(visit = false) {
    if (saving.value) return
    saving.value = true
    const path = `papers/${props.paperId}`
    try {
        const result = visit
            ? await readerApi.post<{ viewed: boolean }>(`${path}/visit`)
            : await readerApi.put<{ viewed: boolean }>(`${path}/progress`, {
                  viewed: !viewed.value,
              })
        if (active) viewed.value = result.viewed
    } catch {
        if (active) message.error('浏览状态更新失败，请重试。')
    } finally {
        saving.value = false
    }
}

onMounted(() => setViewed(true))
onBeforeUnmount(() => {
    active = false
})
</script>

<template>
    <reading-icon-button
        size="medium"
        secondary
        :label="viewed ? '标为未浏览' : '标为已浏览'"
        :icon="viewed ? 'eye-off' : 'eye'"
        :disabled="saving"
        :loading="saving"
        @click="setViewed()"
    />
</template>
