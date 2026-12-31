<script setup lang="ts">
import { NButton, NResult, NSpace } from 'naive-ui'
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import SplitLayout from '../../layouts/SplitLayout.vue'

const props = withDefaults(
    defineProps<{
        kind?: 'not-found' | 'login-required' | 'service-error'
        retry?: () => void
    }>(),
    { kind: 'not-found' },
)

const states = {
    'not-found': {
        status: '404',
        title: '未找到该页面',
        description: '地址可能有误，或链接已失效。你可以返回档案检索，重新查找资料。',
    },
    'login-required': {
        status: '403',
        title: '请先登录',
        description: '访问此页面需要有效的登录会话。',
    },
    'service-error': {
        status: '500',
        title: '服务暂不可用',
        description: '暂时无法读取资料。请稍后重试。',
    },
} as const

const result = computed(() => states[props.kind])
const router = useRouter()
const route = useRoute()
const title = ref<HTMLElement | null>(null)
const canLogin = computed(() => props.kind === 'login-required' && router.hasRoute('account'))

onMounted(() => title.value?.focus())

function goBack() {
    const back = router.options.history.state.back
    if (typeof back === 'string' && back.startsWith('/') && !back.startsWith('//')) {
        const target = router.resolve(back)
        if (target.name && target.name !== 'not-found' && target.fullPath !== route.fullPath) {
            router.back()
            return
        }
    }
    void router.replace({ name: 'archive' })
}

function signIn() {
    void router.push({ name: 'account', query: { redirect: route.fullPath } })
}
</script>

<template>
    <Teleport to="#full-page-result" :disabled="kind !== 'not-found'">
        <component
            :is="kind === 'not-found' ? SplitLayout : 'div'"
            :class="{ 'embedded-result': kind !== 'not-found' }"
        >
            <n-result class="access-result" :status="result.status">
                <h1 ref="title" tabindex="-1">{{ result.title }}</h1>
                <p>{{ result.description }}</p>
                <template #footer>
                    <n-space justify="center">
                        <n-button
                            v-if="kind === 'service-error' && retry"
                            type="primary"
                            @click="retry"
                            >重试读取</n-button
                        >
                        <n-button v-else-if="canLogin" type="primary" @click="signIn"
                            >前往登录</n-button
                        >
                        <router-link v-slot="{ href, navigate }" :to="{ name: 'archive' }" custom>
                            <n-button
                                tag="a"
                                :href="href"
                                :type="
                                    (kind === 'service-error' && retry) || canLogin
                                        ? 'default'
                                        : 'primary'
                                "
                                @click="navigate"
                            >
                                返回档案检索
                            </n-button>
                        </router-link>
                        <n-button v-if="kind === 'not-found'" @click="goBack">返回上一页</n-button>
                    </n-space>
                </template>
            </n-result>
        </component>
    </Teleport>
</template>

<style scoped>
.access-result {
    width: min(100%, 480px);
    padding-block: 32px;
    text-align: center;
}
.access-result h1 {
    margin: 0;
    outline: none;
    font: 600 28px/36px var(--archive-title-font);
}
.access-result p {
    margin: 8px 0 0;
    color: var(--archive-muted);
}
.embedded-result {
    display: grid;
    place-items: center;
    min-height: 55vh;
}
</style>
