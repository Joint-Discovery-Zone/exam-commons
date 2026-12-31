<script setup lang="ts">
import { computed, ref, useTemplateRef, watch } from 'vue'

import type { OptionLayout, PaperItem, QuestionNode } from 'exam-commons-api-client'

import {
    displayedOptions,
    subquestionLabel,
    type ReviewedOptions,
} from '../../features/reading/paperPresentation'
import MarkdownContent from '../MarkdownContent.vue'

const props = defineProps<{
    node: QuestionNode
    item?: { option_layouts?: OptionLayout[]; node_scores?: PaperItem['node_scores'] } | undefined
    preserveOptionLabels?: boolean
    label?: string
    depth?: number
    points?: string | null | undefined
    mode?: 'exam' | undefined
    reviewOptions?: ((node: QuestionNode) => ReviewedOptions | undefined) | undefined
}>()
type AtomicSlot = (props: { node: QuestionNode; label?: string | undefined }) => unknown
defineSlots<{ atomic?: AtomicSlot }>()
const content = computed(() => props.node.content)
const atomic = computed(() => (content.value?.kind === 'ATOMIC' ? content.value.data : null))
const options = computed(() => displayedOptions(props.node, props.item, props.preserveOptionLabels))
const reviewed = computed(() => props.reviewOptions?.(props.node))
const optionList = useTemplateRef<HTMLUListElement>('optionList')
const optionColumns = ref(1)

function optionClass(id: string) {
    const review = reviewed.value
    if (review?.correct?.includes(id)) return 'correct'
    if (review?.selected.includes(id)) return review.correct ? 'incorrect' : 'selected'
}

watch(
    optionList,
    (list, _, cleanup) => {
        if (!list) return
        let measuredWidth = 0

        const measure = () => {
            const style = getComputedStyle(list)
            measuredWidth = parseFloat(style.inlineSize)
            if (!measuredWidth) return
            const gap = parseFloat(style.columnGap)

            // Measure the rendered Markdown and label at their natural width, not the current column width.
            list.toggleAttribute('data-measuring', true)
            const widest = Math.max(
                ...Array.from(list.children, (option) =>
                    parseFloat(getComputedStyle(option).inlineSize),
                ),
            )
            list.removeAttribute('data-measuring')

            const count = list.children.length
            const fits = (columns: number) =>
                widest * columns + gap * (columns - 1) <= measuredWidth
            optionColumns.value = count >= 4 && fits(4) ? 4 : count >= 2 && fits(2) ? 2 : 1
        }

        const resize = new ResizeObserver(([entry]) => {
            if (entry?.contentRect.width !== measuredWidth) measure()
        })
        const contentChanges = new MutationObserver(measure)
        resize.observe(list)
        contentChanges.observe(list, {
            subtree: true,
            childList: true,
            characterData: true,
            attributeFilter: ['class'],
        })
        list.addEventListener('load', measure, true)
        list.addEventListener('error', measure, true)
        document.fonts.addEventListener('loadingdone', measure)
        cleanup(() => {
            resize.disconnect()
            contentChanges.disconnect()
            list.removeEventListener('load', measure, true)
            list.removeEventListener('error', measure, true)
            document.fonts.removeEventListener('loadingdone', measure)
        })
        measure()
    },
    { flush: 'post' },
)
</script>

<template>
    <div class="question-node" :class="mode">
        <div
            v-if="label || points != null || content?.data.stem || content?.kind !== 'COMPOSITE'"
            class="question-line"
        >
            <strong v-if="label" class="question-number">{{ label }}</strong>
            <span v-if="points != null" class="question-points">({{ points }} 分)</span>
            <markdown-content
                v-if="content?.data.stem"
                class="line-stem"
                :text="content.data.stem"
                :blanks="atomic?.type === 'FILL_BLANK'"
            />
            <span v-else-if="!content || content.kind === 'ATOMIC'" class="muted"
                >题干尚未收录。</span
            >
        </div>
        <template v-if="content">
            <ul
                v-if="options.length && mode !== 'exam'"
                ref="optionList"
                class="options"
                :style="{ '--option-columns': optionColumns }"
            >
                <li v-for="option in options" :key="option.id" :class="optionClass(option.id)">
                    <strong>{{ option.label }}.</strong>
                    <markdown-content v-if="option.content" :text="option.content" />
                    <span v-else class="muted">选项内容尚未收录</span>
                </li>
            </ul>
            <div v-if="content.kind === 'COMPOSITE'" class="subquestions">
                <section v-for="(child, index) in content.data.subquestions" :key="child.node.id">
                    <question-content
                        :node="child.node"
                        :item="item"
                        :mode="mode"
                        :review-options="reviewOptions"
                        :preserve-option-labels="preserveOptionLabels"
                        :depth="(depth ?? 0) + 1"
                        :label="subquestionLabel(index, (depth ?? 0) + 1)"
                        :points="
                            item?.node_scores?.find(
                                (entry) => entry.question_node_id === child.node.id,
                            )?.score
                        "
                    >
                        <template #atomic="slotProps">
                            <slot
                                name="atomic"
                                :node="slotProps.node"
                                :label="(depth ? (label ?? '') : '') + (slotProps.label ?? '')"
                            />
                        </template>
                    </question-content>
                </section>
            </div>
            <markdown-content v-if="content.data.notes" class="muted" :text="content.data.notes" />
            <slot v-if="atomic" name="atomic" :node="node" :label="label" />
        </template>
    </div>
</template>

<style scoped>
.options {
    --option-gap: 8px;
    list-style: none;
    padding: 0;
    margin: 12px 0;
    margin-inline-start: 24px;
    display: grid;
    grid-template-columns: repeat(var(--option-columns), minmax(0, 1fr));
    gap: var(--option-gap);
}
.options > li {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: var(--option-gap);
}
.options[data-measuring] > li {
    inline-size: max-content;
}
.subquestions {
    border-left: 2px solid var(--archive-border);
    margin-block: 12px;
    padding-left: 16px;
}
.subquestions section + section {
    margin-top: 14px;
}
.question-line {
    display: flex;
    align-items: baseline;
    gap: 8px;
}
.question-number,
.question-points {
    flex-shrink: 0;
}
.question-number {
    color: var(--archive-text);
    font-variant-numeric: tabular-nums;
    font-weight: 700;
}
.question-points {
    color: var(--archive-muted);
    font-variant-numeric: tabular-nums;
}
.line-stem {
    flex: 1;
    min-width: 0;
}
.options > :is(.selected, .correct, .incorrect) {
    font-weight: 700;
}
.options > .selected {
    color: var(--archive-text);
}
.options > .correct {
    color: var(--archive-primary);
}
.options > .incorrect {
    color: light-dark(#ba1a1a, #f28b8b);
}
</style>
