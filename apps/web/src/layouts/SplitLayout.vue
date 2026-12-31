<script setup lang="ts">
import { NButton, NDatePicker, NPopover } from 'naive-ui'
import { ref, watch } from 'vue'

import { loadDailyPicture } from '../api/dailyPicture'

const now = new Date()
const today = [
    now.getFullYear(),
    String(now.getMonth() + 1).padStart(2, '0'),
    String(now.getDate()).padStart(2, '0'),
].join('-')
const date = ref(today)
const pickerOpen = ref(false)
const picture = ref<Awaited<ReturnType<typeof loadDailyPicture>>>(null)
const imageFailed = ref(false)
const pictureStatus = ref('')

watch(
    date,
    async (value, _, onCleanup) => {
        const controller = new AbortController()
        const image = new Image()
        image.referrerPolicy = 'no-referrer'
        onCleanup(() => {
            controller.abort()
            image.onerror = null
        })
        picture.value = null
        imageFailed.value = false
        pictureStatus.value = ''
        try {
            const result = await loadDailyPicture(value, controller.signal)
            if (controller.signal.aborted) return
            picture.value = result
            if (result?.image) {
                image.onerror = () => {
                    imageFailed.value = true
                }
                image.src = result.image
            } else {
                pictureStatus.value = '该日期暂无图片'
            }
        } catch {
            if (!controller.signal.aborted) pictureStatus.value = '每日图片暂不可用'
        }
    },
    { immediate: true },
)

function selectDate(value: string | null) {
    if (!value || value > today) return
    date.value = value
    pickerOpen.value = false
}

function disableFutureDate(timestamp: number) {
    return timestamp > now.getTime()
}
</script>

<template>
    <div class="split-layout">
        <aside class="daily-panel" aria-label="每日图片与引言">
            <div
                v-if="picture?.image && !imageFailed"
                class="daily-image"
                :style="{ backgroundImage: `url(${JSON.stringify(picture.image)})` }"
                aria-hidden="true"
            />
            <div class="daily-copy">
                <div class="daily-date">
                    <n-popover
                        v-model:show="pickerOpen"
                        trigger="click"
                        placement="top-start"
                        :show-arrow="false"
                    >
                        <template #trigger>
                            <n-button
                                size="small"
                                secondary
                                :aria-label="`选择每日图片日期，当前 ${date}`"
                                >{{ date }}</n-button
                            >
                        </template>
                        <n-date-picker
                            panel
                            type="date"
                            value-format="yyyy-MM-dd"
                            :formatted-value="date"
                            :is-date-disabled="disableFutureDate"
                            :actions="[]"
                            @update:formatted-value="selectDate"
                        />
                    </n-popover>
                    <span v-if="picture?.festival">{{ picture.festival }}</span>
                </div>
                <figure v-if="picture?.quote">
                    <blockquote>{{ picture.quote }}</blockquote>
                    <figcaption v-if="picture.author">{{ picture.author }}</figcaption>
                </figure>
                <p v-if="pictureStatus || imageFailed" role="status">{{
                    pictureStatus || '图片暂不可用'
                }}</p>
            </div>
        </aside>
        <main class="split-main">
            <header class="split-header">
                <router-link class="split-brand" :to="{ name: 'archive' }"
                    >Exam Commons</router-link
                >
            </header>
            <div class="split-content">
                <slot />
            </div>
        </main>
    </div>
</template>

<style scoped>
.split-layout {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    min-height: 100vh;
}
.daily-panel {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: flex-end;
    overflow: hidden;
    background: var(--archive-background);
    color: var(--archive-text);
}
.daily-image {
    position: absolute;
    z-index: -2;
    inset: 0;
    background: center / cover no-repeat;
    pointer-events: none;
}
.daily-copy {
    position: relative;
    width: 100%;
    padding: 24px;
}
.daily-copy::before {
    content: '';
    position: absolute;
    z-index: -1;
    inset: -184px 0 0;
    background: linear-gradient(
        to bottom,
        transparent,
        color-mix(in srgb, var(--archive-background) 50%, transparent) 43%,
        color-mix(in srgb, var(--archive-background) 84%, transparent) 72%,
        var(--archive-background)
    );
    pointer-events: none;
}
.daily-date {
    display: flex;
    align-items: center;
    gap: 12px;
}
.daily-copy figure {
    max-width: 520px;
    margin: 16px 0 0;
}
.daily-copy blockquote {
    margin: 0 0 8px;
    font-size: 18px;
    line-height: 1.65;
}
.daily-copy figcaption,
.daily-copy p {
    font-size: 13px;
}
.daily-copy p {
    margin: 8px 0 0;
}
.split-main {
    display: grid;
    grid-template-rows: auto 1fr;
    padding: 24px;
}
.split-header {
    display: flex;
}
.split-header a {
    text-decoration: none;
}
.split-brand {
    color: var(--archive-text);
    font: 600 16px/24px var(--archive-title-font);
}
.split-content {
    display: grid;
    place-items: center;
}
@media (max-width: 720px) {
    .split-layout {
        grid-template-columns: 1fr;
    }
    .daily-panel {
        display: none;
    }
}
</style>
