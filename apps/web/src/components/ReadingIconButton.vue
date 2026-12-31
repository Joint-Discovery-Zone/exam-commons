<script setup lang="ts">
import {
    Bookmark,
    BookmarkOutline,
    CheckmarkOutline,
    CopyOutline,
    EyeOffOutline,
    EyeOutline,
    InformationCircleOutline,
    TrashOutline,
    GlobeOutline,
    LockClosedOutline,
} from '@vicons/ionicons5'
import { NButton, NIcon, NTooltip } from 'naive-ui'

const icons = {
    bookmark: Bookmark,
    'bookmark-outline': BookmarkOutline,
    trash: TrashOutline,
    public: GlobeOutline,
    private: LockClosedOutline,
    copy: CopyOutline,
    info: InformationCircleOutline,
    check: CheckmarkOutline,
    eye: EyeOutline,
    'eye-off': EyeOffOutline,
}

defineOptions({ inheritAttrs: false })
defineProps<{ label: string; icon?: keyof typeof icons }>()
</script>

<template>
    <n-tooltip>
        <template #trigger>
            <n-button
                quaternary
                circle
                size="small"
                :type="icon === 'check' ? 'primary' : 'default'"
                :aria-label="label"
                v-bind="$attrs"
            >
                <template #icon>
                    <n-icon
                        :component="icons[icon ?? 'copy']"
                        :color="icon === 'bookmark' ? 'var(--exam-mark-color)' : 'currentColor'"
                        aria-hidden="true"
                    />
                </template>
            </n-button>
        </template>
        {{ label }}
    </n-tooltip>
</template>
