<script setup lang="ts">
import type { OAuthGrant } from '@supabase/supabase-js'
import { NAlert, NButton, NCard, NPopconfirm, NSkeleton } from 'naive-ui'
import { onMounted, ref } from 'vue'

import { auth, userId } from '../../api/auth'

const grants = ref<OAuthGrant[]>()
const loading = ref(false)
const revoking = ref('')
const error = ref('')
const notice = ref('')

async function load() {
    const owner = userId.value
    if (!auth || !owner || loading.value) return
    loading.value = true
    error.value = ''
    try {
        const result = await auth.oauth.listGrants()
        if (owner !== userId.value) return
        if (result.error) throw result.error
        grants.value = result.data
    } catch {
        if (owner === userId.value) error.value = '暂时无法读取已授权应用。'
    } finally {
        loading.value = false
    }
}

async function revoke(grant: OAuthGrant) {
    const owner = userId.value
    if (!auth || !owner || revoking.value) return
    revoking.value = grant.client.id
    error.value = ''
    notice.value = ''
    try {
        const { error: failure } = await auth.oauth.revokeGrant({ clientId: grant.client.id })
        if (owner !== userId.value) return
        if (failure && failure.code !== 'oauth_consent_not_found') throw failure
        grants.value = grants.value?.filter((item) => item.client.id !== grant.client.id)
        notice.value = `已撤销 ${grant.client.name} 的授权。`
    } catch {
        if (owner === userId.value) error.value = '无法撤销授权，请重试。'
    } finally {
        revoking.value = ''
    }
}

onMounted(load)
</script>

<template>
    <n-card title="已授权应用">
        <n-alert v-if="error" type="error">
            {{ error }}
            <n-button v-if="!grants" text @click="load">重试</n-button>
        </n-alert>
        <n-alert v-else-if="notice" type="success" role="status">{{ notice }}</n-alert>
        <n-skeleton v-if="loading" text :repeat="2" />
        <p v-else-if="grants?.length === 0" class="empty">尚未授权任何应用。</p>
        <ul v-else-if="grants?.length" class="grants">
            <li v-for="grant in grants" :key="grant.client.id">
                <span>{{ grant.client.name }}</span>
                <n-popconfirm @positive-click="revoke(grant)">
                    <template #trigger>
                        <n-button
                            size="small"
                            :loading="revoking === grant.client.id"
                            :disabled="!!revoking"
                            >撤销授权</n-button
                        >
                    </template>
                    撤销后，{{ grant.client.name }} 将不能再代表你访问 Exam Commons API。
                </n-popconfirm>
            </li>
        </ul>
    </n-card>
</template>

<style scoped>
.empty {
    margin: 0;
    color: var(--archive-muted);
}
.grants {
    display: grid;
    gap: 12px;
    margin: 0;
    padding: 0;
    list-style: none;
}
.grants li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    overflow-wrap: anywhere;
}
.grants .n-button {
    flex: none;
}
.n-alert {
    margin-bottom: 12px;
}
</style>
