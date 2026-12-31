<script setup lang="ts">
import { NCard, NList, NListItem, NTag } from 'naive-ui'
import { computed } from 'vue'

import type { QuestionRevision, Revision, RevisionContext } from 'exam-commons-api-client'

const props = defineProps<{
    revision: QuestionRevision
    current?: string
    context: RevisionContext
    history: Revision[]
}>()

const appearances = computed(() => props.context.appearances ?? [])
const hasPaper = computed(() => appearances.value.some((entry) => entry.kind === 'PAPER'))
const versions = computed(
    () => new Map([...props.history, props.revision].map((item) => [item.id, item.version])),
)

function reference(id: string) {
    if (id === props.revision.id) return '引用本版 v' + props.revision.version
    const version = versions.value.get(id)
    if (version !== undefined)
        return '引用' + (id === props.current ? '当前版' : '历史版') + ' v' + version
    return '引用题目版本 ' + id.slice(0, 8)
}
</script>

<template>
    <div class="question-sidebar">
        <n-card size="small" title="知识点">
            <template #header-extra
                ><span class="muted">{{ context.tags?.length ?? 0 }} 个标签</span></template
            >
            <div v-if="context.tags?.length" class="tags">
                <router-link
                    v-for="tag in context.tags"
                    :key="tag.id"
                    :to="{ name: 'question-archive', query: { tag_id: tag.id } }"
                >
                    <n-tag size="small" :bordered="false">{{ tag.name }}</n-tag>
                </router-link>
            </div>
            <p v-else class="muted">暂无知识点标签</p>
        </n-card>

        <n-card size="small" title="收录记录">
            <template #header-extra
                ><span class="muted">{{ appearances.length }} 处</span></template
            >
            <n-list v-if="appearances.length" size="small">
                <n-list-item v-for="entry in appearances" :key="entry.kind + '-' + entry.item_id">
                    <router-link
                        :to="{
                            ...(entry.kind === 'PAPER'
                                ? {
                                      name: 'paper',
                                      params: { paperId: entry.paper_id },
                                      query: { revision: entry.paper_revision_id },
                                  }
                                : {
                                      name: 'assignment',
                                      params: { assignmentId: entry.assignment_id },
                                  }),
                            hash: '#item-' + entry.item_id,
                        }"
                    >
                        {{ entry.name }}
                    </router-link>
                    <div class="muted location">
                        {{ entry.kind === 'PAPER' ? '试卷版本 v' + entry.paper_version : '作业' }} ·
                        {{
                            entry.number
                                ? '题号 ' + entry.number
                                : '第 ' + (entry.position + 1) + ' 题'
                        }}
                        <span>（{{ reference(entry.question_revision_id) }}）</span>
                    </div>
                </n-list-item>
            </n-list>
            <p v-else class="muted">暂无可见收录记录</p>
            <p v-if="hasPaper" class="muted footnote"
                >原始资料见对应试卷的「来源与审核」。引用其他题版的题位不代表本版见于原卷。</p
            >
        </n-card>
    </div>
</template>

<style scoped>
.question-sidebar {
    display: grid;
    gap: 12px;
}
a {
    color: var(--archive-primary);
    text-decoration: none;
}
a:hover {
    text-decoration: underline;
}
.tags {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
}
.tags a:hover :deep(.n-tag) {
    color: var(--archive-primary);
}
.muted {
    color: var(--archive-muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
}
p {
    margin: 0;
}
.footnote {
    border-top: 1px solid var(--archive-border);
    padding-top: 8px;
}
.location {
    margin-top: 3px;
}
</style>
