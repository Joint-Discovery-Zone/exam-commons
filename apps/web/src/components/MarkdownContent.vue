<script setup lang="ts">
import { ref, watch } from 'vue'

import { renderMarkdown } from 'exam-commons-markdown'

import 'exam-commons-markdown/katex.css'
import { readerApi } from '../api/archive'
import { userId } from '../api/auth'

const props = defineProps<{
    text: string
    blanks?: boolean
    paperBody?: boolean
    preview?: boolean
}>()
const html = ref('')
watch(
    () => [props.text, props.blanks, props.preview, userId.value] as const,
    async ([text, blanks, preview, user], _, cleanup) => {
        let active = true
        cleanup(() => {
            active = false
        })
        const assets = new Set<string>()
        const options = { blanks, interactive: !preview }
        html.value = renderMarkdown(text, {
            ...options,
            resolveAsset(id) {
                assets.add(id)
                return readerApi.assetUrl(id)
            },
        })
        if (!user || !assets.size) return
        const urls = new Map<string, string>()
        await Promise.allSettled(
            [...assets].map(async (id) => {
                const { signed_url } = await readerApi.get<{ signed_url: string }>(
                    `assets/${id}/file?url=true`,
                )
                urls.set(id, signed_url)
            }),
        )
        if (active)
            html.value = renderMarkdown(text, {
                ...options,
                resolveAsset: (id) => urls.get(id) ?? readerApi.assetUrl(id),
            })
    },
    { immediate: true },
)
</script>

<template>
    <div class="markdown-content" :class="{ 'paper-body-markdown': paperBody }" v-html="html" />
</template>

<style scoped>
.markdown-content {
    line-height: 1.7;
    overflow-wrap: anywhere;
}
.paper-body-markdown :deep(> :is(h1, h2)) {
    border-bottom: 1px solid var(--archive-border);
    padding-bottom: 0.3em;
}
.markdown-content :deep(p) {
    margin: 0 0 0.65em;
}
.markdown-content :deep(p:last-child) {
    margin-bottom: 0;
}
.markdown-content :deep(img) {
    max-width: 100%;
    height: auto;
}
.markdown-content :deep(pre),
.markdown-content :deep(.katex-display),
.markdown-content :deep(table) {
    max-width: 100%;
    overflow-x: auto;
}
.markdown-content :deep(table) {
    display: block;
    border-collapse: collapse;
}
.markdown-content :deep(td),
.markdown-content :deep(th) {
    border: 1px solid var(--archive-border);
    padding: 4px 8px;
}
.markdown-content :deep(.exam-blank) {
    display: inline-block;
    border-bottom: 1px solid currentColor;
}
</style>
