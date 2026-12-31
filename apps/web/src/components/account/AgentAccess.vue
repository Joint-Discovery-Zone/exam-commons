<script setup lang="ts">
import { NAlert, NButton, NCard, useMessage } from 'naive-ui'
import { onMounted, ref } from 'vue'

import OAuthGrants from './OAuthGrants.vue'

const message = useMessage()
const endpoint = ref('')
const loading = ref(true)
const error = ref('')

async function loadEndpoint() {
    loading.value = true
    error.value = ''
    try {
        const response = await fetch('/.well-known/oauth-protected-resource/mcp', {
            credentials: 'omit',
            signal: AbortSignal.timeout(10_000),
        })
        if (
            response.status === 404 ||
            (response.ok && response.headers.get('Content-Type')?.includes('text/html'))
        ) {
            error.value = '此实例尚未提供 MCP 接入。'
            return
        }
        if (!response.ok) throw new Error()
        const { resource } = (await response.json()) as { resource?: unknown }
        if (typeof resource !== 'string') throw new Error()
        const url = new URL(resource)
        if (!['https:', 'http:'].includes(url.protocol) || url.pathname !== '/mcp') {
            throw new Error()
        }
        endpoint.value = url.href
    } catch {
        error.value = '暂时无法读取 MCP 连接地址。'
    } finally {
        loading.value = false
    }
}

async function copyEndpoint() {
    try {
        await navigator.clipboard.writeText(endpoint.value)
        message.success('已复制 MCP 地址。')
    } catch {
        message.error('无法自动复制，请手动选择并复制地址。')
    }
}

onMounted(loadEndpoint)
</script>

<template>
    <n-card title="连接 Exam Commons MCP">
        <div class="mcp-guide">
            <p v-if="loading" role="status">正在读取 MCP 连接地址…</p>
            <n-alert v-else-if="error" type="warning">
                {{ error }} <n-button text @click="loadEndpoint">重试</n-button>
            </n-alert>
            <div v-else class="endpoint">
                <code aria-label="MCP 服务器地址">{{ endpoint }}</code>
                <n-button size="small" @click="copyEndpoint">复制地址</n-button>
            </div>
            <ol class="steps">
                <li
                    >在支持远程 MCP 和 OAuth 动态客户端注册（DCR）的 Agent 客户端中，添加名为
                    exam-commons 的服务器。</li
                >
                <li
                    >选择 Streamable HTTP，认证方式为 OAuth，粘贴 MCP
                    地址。客户端会自动注册，无需填写 OAuth 客户端 ID 或密钥。</li
                >
                <li
                    >从客户端发起连接，在 Exam Commons
                    核对账号并授权。连接后即可在客户端查看可用工具。</li
                >
            </ol>
            <p>连接不需要手动填入 API 密钥或访问令牌。你可以在下方撤销客户端授权。</p>
        </div>
    </n-card>
    <OAuthGrants />
</template>

<style scoped>
.mcp-guide,
.steps {
    display: grid;
    gap: 12px;
}
.endpoint {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px 12px;
}
.endpoint code {
    overflow-wrap: anywhere;
}
.steps {
    gap: 8px;
    padding-inline-start: 1.5em;
}
p,
.steps {
    margin: 0;
}
</style>
