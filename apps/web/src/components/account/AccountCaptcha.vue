<script setup lang="ts">
import { NButton } from 'naive-ui'
import { onBeforeUnmount, onMounted, ref } from 'vue'

import { loadTurnstile } from '../../features/account/turnstile'

const props = defineProps<{ siteKey: string; action: string; busy: boolean }>()
const token = defineModel<string>({ required: true })
const container = ref<HTMLDivElement>()
const failed = ref(false)
let turnstile: Awaited<ReturnType<typeof loadTurnstile>> | undefined
let widgetId: string | undefined
let mounted = false

function fail() {
    if (!mounted) return true
    token.value = ''
    failed.value = true
    return true
}

async function render() {
    try {
        turnstile = await loadTurnstile()
        const element = container.value
        if (!mounted || !element) return
        widgetId = turnstile.render(element, {
            sitekey: props.siteKey,
            action: props.action,
            size: element.clientWidth < 300 ? 'compact' : 'flexible',
            appearance: 'interaction-only',
            retry: 'never',
            'response-field': false,
            'refresh-expired': 'auto',
            'refresh-timeout': 'manual',
            callback: (value) => {
                if (!mounted) return
                failed.value = false
                token.value = value
            },
            'error-callback': fail,
            'expired-callback': () => {
                if (mounted) token.value = ''
            },
            'timeout-callback': fail,
        })
    } catch {
        fail()
    }
}

function reset() {
    token.value = ''
    failed.value = false
    if (widgetId) turnstile?.reset(widgetId)
    else void render()
}

onMounted(() => {
    mounted = true
    void render()
})
onBeforeUnmount(() => {
    mounted = false
    if (widgetId) turnstile?.remove(widgetId)
})
defineExpose({ reset })
</script>

<template>
    <div class="account-captcha">
        <div ref="container" />
        <div v-if="failed" class="captcha-status">
            <span role="status">人机验证未完成，请重试。</span>
            <n-button text type="primary" :disabled="busy" @click="reset">重新验证</n-button>
        </div>
        <span v-else-if="!token" class="captcha-status" role="status">正在进行人机验证…</span>
    </div>
</template>

<style scoped>
.captcha-status {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-block: 0 12px;
}
</style>
