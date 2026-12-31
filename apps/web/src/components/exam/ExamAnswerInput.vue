<script setup lang="ts">
import { NCheckbox, NCheckboxGroup, NInput, NRadio, NRadioGroup } from 'naive-ui'
import { computed } from 'vue'

import type { PaperItem, QuestionNode } from 'exam-commons-api-client'
import { countBlanks } from 'exam-commons-markdown'

import type { ResponseValue } from '../../api/selfTests'
import { displayedOptions, trueFalseOption } from '../../features/reading/paperPresentation'
import MarkdownContent from '../MarkdownContent.vue'

const props = defineProps<{
    node: QuestionNode
    item: PaperItem
    answer: ResponseValue | null
    disabled: boolean
    label: string
}>()
const emit = defineEmits<{ change: [answer: ResponseValue | null] }>()
const atomic = computed(() =>
    props.node.content?.kind === 'ATOMIC' ? props.node.content.data : null,
)
const options = computed(() => displayedOptions(props.node, props.item))
const list = computed(() => (Array.isArray(props.answer) ? props.answer : []))
const textAnswer = computed(() => (typeof props.answer === 'string' ? props.answer : ''))
const radioValue = computed(() =>
    typeof props.answer === 'boolean' ? trueFalseOption(props.answer).id : textAnswer.value,
)
// Count exactly the blanks shown by the shared renderer, never consult reference answers.
const blankCount = computed(() =>
    atomic.value?.type === 'FILL_BLANK' ? countBlanks(atomic.value.stem ?? '') : 0,
)
const blanks = computed(() => {
    const values =
        props.answer && typeof props.answer === 'object' && !Array.isArray(props.answer)
            ? props.answer
            : {}
    return Array.from({ length: blankCount.value }, (_, i) => values[String(i + 1)] ?? '')
})

function updateChoices(values: (string | number)[]) {
    const ids = options.value
        .filter((option) => values.includes(option.id))
        .map((option) => option.id)
    emit('change', ids.length ? ids : null)
}

function clearSelectedOption(event: MouseEvent, optionId: string) {
    // The label forwards the click to its radio; handle only that one event.
    if (
        !props.disabled &&
        event.target instanceof HTMLInputElement &&
        radioValue.value === optionId
    ) {
        emit('change', null)
    }
}

function updateBlank(index: number, text: string) {
    const values = [...blanks.value]
    values[index] = text
    const entries = values.flatMap((value, i) => (value.trim() ? [[String(i + 1), value]] : []))
    emit('change', entries.length ? Object.fromEntries(entries) : null)
}
</script>

<template>
    <fieldset v-if="atomic" class="answer-field" :disabled="disabled">
        <legend class="visually-hidden">{{ label }}</legend>
        <n-radio-group
            v-if="atomic.type === 'SINGLE_CHOICE' || atomic.type === 'TRUE_FALSE'"
            :value="radioValue"
            :disabled="disabled"
            class="choices"
            :name="item.id + '-' + node.id"
            @update:value="emit('change', atomic.type === 'TRUE_FALSE' ? $event === 'A' : $event)"
        >
            <n-radio
                v-for="option in options"
                :key="option.id"
                :value="option.id"
                class="choice"
                :class="{ chosen: radioValue === option.id }"
                @click="clearSelectedOption($event, option.id)"
            >
                <span class="choice-content"
                    ><strong>{{ option.label }}</strong
                    ><markdown-content :text="option.content ?? '选项内容尚未收录'"
                /></span>
            </n-radio>
        </n-radio-group>
        <n-checkbox-group
            v-else-if="atomic.type === 'MULTIPLE_CHOICE'"
            class="choices"
            :value="list ?? []"
            :disabled="disabled"
            @update:value="updateChoices"
        >
            <n-checkbox
                v-for="option in options"
                :key="option.id"
                :value="option.id"
                class="choice"
                :class="{ chosen: list?.includes(option.id) }"
            >
                <span class="choice-content"
                    ><strong>{{ option.label }}</strong
                    ><markdown-content :text="option.content ?? '选项内容尚未收录'"
                /></span>
            </n-checkbox>
        </n-checkbox-group>
        <label v-else-if="blankCount" v-for="(blank, index) in blanks" :key="index" class="blank">
            <span>第 {{ index + 1 }} 空</span>
            <n-input
                :value="blank"
                :disabled="disabled"
                :input-props="{ 'aria-label': label + ' · 第 ' + (index + 1) + ' 空' }"
                @update:value="updateBlank(index, $event)"
            />
        </label>
        <n-input
            v-else-if="atomic.type === 'SUBJECTIVE'"
            type="textarea"
            :value="textAnswer"
            :disabled="disabled"
            :input-props="{ 'aria-label': label }"
            @update:value="emit('change', $event.trim() ? $event : null)"
        />
    </fieldset>
</template>

<style scoped>
.answer-field {
    margin: 16px 0 0;
    border: 0;
    padding: 0;
    min-width: 0;
}
.visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
}
.choices {
    display: grid;
    gap: 8px;
}
.choice {
    display: flex;
    align-items: baseline;
    margin: 0;
    padding: 12px;
    border: 1px solid var(--archive-border);
    border-radius: 8px;
}
.choice:hover {
    border-color: var(--archive-primary);
}
.chosen {
    border-color: var(--archive-primary);
    background: var(--exam-green);
}
.choice-content {
    display: flex;
    align-items: baseline;
    gap: 10px;
}
.blank {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
    gap: 12px;
    margin-bottom: 8px;
}
</style>
