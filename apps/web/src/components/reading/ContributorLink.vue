<script setup lang="ts">
import { NAvatar, useThemeVars } from 'naive-ui'
import { computed } from 'vue'

import { archiveApi } from '../../api/archive'
import type { Contributor } from '../../features/reading/readingDetails'

const props = defineProps<{ contributor: Contributor | undefined }>()
const theme = useThemeVars()
const initial = computed(() => Array.from(props.contributor?.name ?? '')[0])
</script>

<template>
    <router-link
        v-if="contributor"
        class="contributor-link"
        :to="{ name: 'contributor', params: { username: contributor.username } }"
    >
        <n-avatar
            class="contributor-avatar"
            round
            :size="18"
            v-bind="contributor.avatarId ? { src: archiveApi.assetUrl(contributor.avatarId) } : {}"
            object-fit="cover"
            aria-hidden="true"
        >
            <template v-if="!contributor.avatarId" #default>{{ initial }}</template>
            <template #fallback>{{ initial }}</template>
        </n-avatar>
        <span class="contributor-name">{{ contributor.name }}</span>
    </router-link>
    <slot v-else name="fallback" />
</template>

<style scoped>
.contributor-link {
    display: inline-flex;
    max-width: 100%;
    min-width: 0;
    align-items: center;
    vertical-align: middle;
    gap: 5px;
    padding: 2px 7px 2px 2px;
    border-radius: 999px;
    background: color-mix(in srgb, v-bind('theme.textColor2') 8%, transparent);
    color: v-bind('theme.textColor2');
    font-size: 13px;
    font-weight: 500;
    line-height: 1.35;
    text-decoration: none;
    transition:
        background-color 150ms ease,
        color 150ms ease;
}
.contributor-link:hover,
.contributor-link:focus-visible {
    background: color-mix(in srgb, v-bind('theme.primaryColor') 12%, transparent);
    color: v-bind('theme.primaryColor');
}
.contributor-link:focus-visible {
    outline: 2px solid v-bind('theme.primaryColor');
    outline-offset: 2px;
}
.contributor-avatar {
    flex: none;
    background: color-mix(in srgb, v-bind('theme.primaryColor') 16%, v-bind('theme.cardColor'));
    color: v-bind('theme.primaryColor');
}
.contributor-name {
    overflow-wrap: anywhere;
}
</style>
