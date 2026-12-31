<script setup lang="ts">
import type { OAuthAuthorizationDetails } from '@supabase/supabase-js'
import { NAlert, NButton, NSpin } from 'naive-ui'
import { computed, ref, watch } from 'vue'
import { useRoute } from 'vue-router'

import { auth, userId } from '../../api/auth'
import { loadOwnProfile } from '../../api/ownProfile'
import { profileRoles } from '../../features/account/profileRoles'
import SplitLayout from '../../layouts/SplitLayout.vue'

const route = useRoute()
const authorizationId = computed(() => {
    const value = route.query.authorization_id
    return typeof value === 'string' ? value : ''
})
const loginTarget = computed(() => ({ name: 'account', query: { redirect: route.fullPath } }))
const request = ref<OAuthAuthorizationDetails>()
const communityRole = ref('')
const loading = ref(false)
const decision = ref<'approve' | 'deny'>()
const error = ref('')

watch(
    [authorizationId, userId],
    async ([id, owner], _, onCleanup) => {
        let current = true
        onCleanup(() => {
            current = false
        })
        request.value = undefined
        communityRole.value = ''
        decision.value = undefined
        error.value = ''
        loading.value = false
        if (!auth || !owner || !id) return

        loading.value = true
        try {
            const result = await auth.oauth.getAuthorizationDetails(id)
            if (!current) return
            if (result.error) throw result.error
            if ('redirect_url' in result.data) {
                window.location.replace(result.data.redirect_url)
                return
            }
            if (result.data.user.id !== owner) throw new Error()
            const profile = await loadOwnProfile().catch(() => undefined)
            if (!current) return
            communityRole.value = profile?.id === owner ? profileRoles[profile.role] : '暂无法读取'
            request.value = result.data
        } catch {
            if (current) error.value = '无法读取授权请求。请返回应用重新发起授权。'
        } finally {
            if (current) loading.value = false
        }
    },
    { immediate: true, flush: 'sync' },
)

async function decide(action: 'approve' | 'deny') {
    const details = request.value
    if (!auth || !details || details.user.id !== userId.value || decision.value) return
    decision.value = action
    error.value = ''
    try {
        const options = { skipBrowserRedirect: true }
        const result =
            action === 'approve'
                ? await auth.oauth.approveAuthorization(details.authorization_id, options)
                : await auth.oauth.denyAuthorization(details.authorization_id, options)
        if (request.value !== details) return
        if (result.error) throw result.error
        window.location.replace(result.data.redirect_url)
    } catch {
        if (request.value === details) {
            error.value = '未能提交授权决定，请重试。如果请求已失效，请返回应用重新发起授权。'
            decision.value = undefined
        }
    }
}
</script>

<template>
    <split-layout>
        <section class="consent" aria-labelledby="consent-title">
            <h1 id="consent-title">授权应用</h1>
            <n-alert v-if="!authorizationId" type="error"
                >缺少授权请求。请从要连接的应用重新发起授权。</n-alert
            >
            <template v-else-if="!userId">
                <p>请先登录 Exam Commons，再继续授权。</p>
                <n-button tag="a" :href="$router.resolve(loginTarget).href" type="primary"
                    >登录 Exam Commons</n-button
                >
            </template>
            <n-spin v-else-if="loading" description="正在读取授权请求…" />
            <template v-else>
                <n-alert v-if="error" type="error">{{ error }}</n-alert>
                <template v-if="request">
                    <p
                        ><strong>{{ request.client.name }}</strong> 请求以你的身份访问 Exam Commons
                        API。</p
                    >
                    <dl>
                        <dt>当前账户</dt>
                        <dd>{{ request.user.email }}</dd>
                        <dt>社区角色</dt>
                        <dd>{{ communityRole }}</dd>
                    </dl>
                    <p
                        >允许后，应用可执行你当前账户有权执行的所有 API
                        操作，包括读取和修改数据。你可以在「个人中心 → Agent 接入」中撤销授权。</p
                    >
                    <div class="actions">
                        <n-button
                            :loading="decision === 'deny'"
                            :disabled="!!decision"
                            @click="decide('deny')"
                            >拒绝</n-button
                        >
                        <n-button
                            type="primary"
                            :loading="decision === 'approve'"
                            :disabled="!!decision"
                            @click="decide('approve')"
                            >允许访问</n-button
                        >
                    </div>
                </template>
            </template>
        </section>
    </split-layout>
</template>

<style scoped>
.consent {
    display: grid;
    gap: 16px;
    width: min(100%, 420px);
    padding-block: 32px;
    overflow-wrap: anywhere;
}
h1,
p,
dl,
dd {
    margin: 0;
}
h1 {
    font: 600 24px/32px var(--archive-title-font);
}
dl {
    display: grid;
    gap: 4px;
}
dt {
    color: var(--archive-muted);
    font-size: 13px;
}
dd + dt {
    margin-top: 8px;
}
.actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 12px;
}
</style>
