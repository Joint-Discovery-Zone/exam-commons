<script setup lang="ts">
import {
    darkTheme,
    dateZhCN,
    NConfigProvider,
    NGlobalStyle,
    NMessageProvider,
    zhCN,
} from 'naive-ui'
import { onMounted, onUnmounted, ref } from 'vue'

import { archiveTheme, darkArchiveTheme } from './theme/archive'

const preference = window.matchMedia('(prefers-color-scheme: dark)')
const isDark = ref(preference.matches)

function syncColorScheme() {
    isDark.value = preference.matches
}

onMounted(() => preference.addEventListener('change', syncColorScheme))
onUnmounted(() => preference.removeEventListener('change', syncColorScheme))
</script>

<template>
    <n-config-provider
        class="app-shell"
        :data-theme="isDark ? 'dark' : 'light'"
        :theme="isDark ? darkTheme : null"
        :theme-overrides="isDark ? darkArchiveTheme : archiveTheme"
        :locale="zhCN"
        :date-locale="dateZhCN"
    >
        <n-global-style />
        <n-message-provider>
            <div id="full-page-result" />
            <div class="route-content">
                <router-view />
            </div>
        </n-message-provider>
    </n-config-provider>
</template>

<style>
*,
*::before,
*::after {
    box-sizing: border-box;
}
body {
    margin: 0;
    min-width: 320px;
}

/* A full-page 404 replaces the route chrome without changing its URL. */
.route-content {
    display: contents;
}
#full-page-result:has(> .split-layout) + .route-content {
    display: none;
}

.app-shell {
    color-scheme: light;
    --archive-background: #fafafc;
    --archive-surface: #fff;
    --archive-surface-hover: #f7f7fa;
    --archive-text: #1f2225;
    --archive-muted: #5c626b;
    --archive-border: #e0e0e6;
    --archive-missing-surface: #fff4dd;
    --archive-missing-text: #754500;
    --archive-primary: #006a37;
    --exam-mark-color: #a67800;
    --archive-title-font: Archivo, Lato, system-ui, sans-serif;
    min-height: 100vh;
    background: var(--archive-background);
    color: var(--archive-text);
}

.app-shell[data-theme='dark'] {
    color-scheme: dark;
    --archive-background: #101014;
    --archive-surface: #18181c;
    --archive-surface-hover: #1e1e22;
    --archive-text: #e6e6ea;
    --archive-muted: #a1a1aa;
    --archive-border: #2e2e33;
    --archive-missing-surface: #362719;
    --archive-missing-text: #f1cf9d;
    --archive-primary: #63e2b7;
    --exam-mark-color: #facc4b;
}

.archive-container {
    width: 100%;
    max-width: 1120px;
    margin-inline: auto;
    padding-inline: 24px;
}

.app-shell :is(a, button, [role='tab']):focus-visible {
    outline: 2px solid var(--archive-primary);
    outline-offset: 3px;
}
</style>
