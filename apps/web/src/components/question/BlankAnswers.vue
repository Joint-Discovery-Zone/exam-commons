<script setup lang="ts">
import { computed } from 'vue'

import { countBlanks } from 'exam-commons-markdown'

import MarkdownContent from '../MarkdownContent.vue'

const props = defineProps<{
    stem: string
    answers: Record<number, { values: string[]; notes?: string | null }>
    missing: string
}>()
const count = computed(() => countBlanks(props.stem))
</script>

<template>
    <span v-if="!count" class="hint">{{ missing }}</span>
    <template v-for="index in count" :key="index">
        <span v-if="index > 1" class="hint">；</span>
        <template v-if="answers[index]?.values.length">
            <template v-for="(value, alternative) in answers[index]?.values" :key="alternative">
                <span v-if="alternative > 0" class="hint"> 或 </span>
                <span class="literal">{{ value }}</span>
            </template>
            <template v-if="answers[index]?.notes">
                <span class="hint">（</span>
                <markdown-content class="blank-note" :text="answers[index].notes" />
                <span class="hint">）</span>
            </template>
        </template>
        <span v-else class="hint">{{ missing }}</span>
    </template>
</template>

<style scoped>
.hint {
    color: var(--archive-muted);
    white-space: pre-wrap;
}
.literal {
    white-space: break-spaces;
}
.blank-note,
.blank-note :deep(p) {
    display: inline;
}
</style>
