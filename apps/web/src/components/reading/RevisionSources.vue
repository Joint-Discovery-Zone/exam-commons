<script setup lang="ts">
import { NAlert, NButton, NEmpty, NList, NListItem, NTime } from 'naive-ui'
import { ref, shallowRef, watch } from 'vue'

import type { RevisionContext } from 'exam-commons-api-client'

import { readerApi } from '../../api/archive'
import { verificationLabels, verificationSummary } from '../../features/reading/readingDetails'
import MarkdownContent from '../MarkdownContent.vue'

const props = defineProps<{ context: RevisionContext; showAuditDetails?: boolean }>()
const links = ref<Record<string, string>>({})
const pending = ref('')
const error = ref('')
const sourceAudits = shallowRef(new Map<string, { conclusion: string; date: string }>())

watch(
    () => props.context.sources,
    async (sources, _, cleanup) => {
        if (!sources || !props.showAuditDetails) return
        let active = true
        cleanup(() => {
            active = false
        })
        const results = await Promise.all(
            sources.map(async (source) => {
                const detail = await readerApi
                    .get<RevisionContext>('sources/' + source.id + '/context')
                    .catch(() => undefined)
                const date = detail?.reviews[0]?.created_at
                if (!date) return []
                return [
                    [
                        source.id,
                        {
                            conclusion: verificationSummary(detail?.verification_status[source.id]),
                            date,
                        },
                    ],
                ] as const
            }),
        )
        if (active) sourceAudits.value = new Map(results.flat())
    },
    { immediate: true },
)

async function getLink(id: string) {
    pending.value = id
    error.value = ''
    try {
        const { signed_url } = await readerApi.get<{ signed_url: string }>(
            `assets/${encodeURIComponent(id)}/file?url=true`,
        )
        if (!['http:', 'https:'].includes(new URL(signed_url).protocol)) throw new Error()
        links.value[id] = signed_url
    } catch {
        error.value = '无法读取此附件。'
    } finally {
        pending.value = ''
    }
}
</script>

<template>
    <template v-if="context.sources">
        <h3>可见来源</h3>
        <n-empty v-if="!context.sources.length" description="暂无可见来源" />
        <n-list v-else bordered>
            <n-list-item v-for="source in context.sources" :key="source.id">
                <strong>{{ source.name || '来源' }}</strong>
                <markdown-content
                    v-if="typeof source.description === 'string'"
                    :text="source.description"
                />
                <div v-if="sourceAudits.has(source.id)" class="muted">
                    {{ sourceAudits.get(source.id)?.conclusion }} ·
                    <n-time
                        :time="new Date(sourceAudits.get(source.id)?.date ?? '')"
                        format="yyyy-MM-dd"
                    />
                </div>
                <div v-if="Array.isArray(source.asset_ids)" class="assets">
                    <template v-for="(id, index) in source.asset_ids" :key="id">
                        <a
                            v-if="links[id]"
                            :href="links[id]"
                            target="_blank"
                            rel="noopener noreferrer"
                            >打开附件 {{ index + 1 }}</a
                        >
                        <n-button
                            v-else
                            size="small"
                            :loading="pending === id"
                            :disabled="!!pending"
                            @click="getLink(id)"
                            >获取附件 {{ index + 1 }} 链接</n-button
                        >
                    </template>
                </div>
            </n-list-item>
        </n-list>
        <n-alert v-if="error" type="error">{{ error }}</n-alert>
    </template>
    <h3>审核记录</h3>
    <n-empty v-if="!context.reviews.length" description="暂无可见审核记录" />
    <n-list v-else bordered>
        <n-list-item v-for="review in context.reviews" :key="review.id">
            <strong
                >{{ review.claim_type }} ·
                {{ verificationLabels[String(review.result)] ?? review.result }}</strong
            >
            <div v-if="showAuditDetails" class="muted"
                ><n-time :time="new Date(review.created_at)" format="yyyy-MM-dd"
            /></div>
            <markdown-content v-if="typeof review.comment === 'string'" :text="review.comment" />
        </n-list-item>
    </n-list>
</template>

<style scoped>
.assets {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 8px;
}
.assets a {
    color: var(--archive-primary);
}
.muted {
    color: var(--archive-muted);
    font-variant-numeric: tabular-nums;
}
</style>
