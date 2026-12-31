<script setup lang="ts">
import { BookOutline } from '@vicons/ionicons5'
import { NAvatar, NButton, NIcon, NLayout, NLayoutContent, NLayoutHeader } from 'naive-ui'
import { computed, watch } from 'vue'
import { useRoute } from 'vue-router'

import { archiveApi } from '../api/archive'
import { userId } from '../api/auth'
import { loadOwnProfile, ownProfile } from '../api/ownProfile'

const route = useRoute()
const avatar = computed(() => ownProfile.value?.avatar_id)
const initial = computed(
    () => [...(ownProfile.value?.display_name || ownProfile.value?.username || '我')][0],
)
watch(
    userId,
    (id) => {
        if (id) void loadOwnProfile().catch(() => {})
    },
    { immediate: true },
)
</script>

<template>
    <n-layout
        class="archive-layout"
        :class="{
            'reading-layout':
                route.name === 'paper' ||
                route.name === 'assignment' ||
                route.name === 'question' ||
                route.name === 'me' ||
                route.name === 'contributor',
            'sticky-header': route.name === 'me' || route.name === 'contributor',
        }"
    >
        <n-layout-header class="archive-header" bordered>
            <div class="archive-container archive-header-inner">
                <router-link class="archive-brand" :to="{ name: 'archive' }">
                    <n-icon :component="BookOutline" :size="22" aria-hidden="true" />
                    <span>Exam Commons</span>
                </router-link>
                <nav class="archive-nav" aria-label="主导航">
                    <router-link
                        :to="{ name: 'archive' }"
                        :class="{ 'reading-active': route.name === 'paper' }"
                        >试卷档案</router-link
                    >
                    <router-link
                        :to="{ name: 'assignment-archive' }"
                        :class="{ 'reading-active': route.name === 'assignment' }"
                        >作业档案</router-link
                    >
                    <router-link
                        :to="{ name: 'question-archive' }"
                        :class="{ 'reading-active': route.name === 'question' }"
                        >题目档案</router-link
                    >
                    <router-link v-if="userId" :to="{ name: 'my-self-tests' }"
                        >我的自测</router-link
                    >
                    <router-link :to="{ name: 'me' }">个人中心</router-link>
                </nav>
                <div class="archive-account">
                    <router-link
                        v-if="userId"
                        class="account-avatar"
                        :to="
                            ownProfile
                                ? { name: 'contributor', params: { username: ownProfile.username } }
                                : { name: 'me' }
                        "
                        :aria-label="ownProfile ? '我的公开主页' : '个人中心'"
                    >
                        <n-avatar
                            round
                            :size="36"
                            v-bind="avatar ? { src: archiveApi.assetUrl(avatar) } : {}"
                        >
                            <template v-if="!avatar" #default>{{ initial }}</template>
                            <template #fallback>{{ initial }}</template>
                        </n-avatar>
                    </router-link>
                    <template v-else>
                        <router-link
                            v-slot="{ href, navigate }"
                            :to="{ name: 'account', query: { redirect: route.fullPath } }"
                            custom
                        >
                            <n-button tag="a" :href="href" @click="navigate">登录</n-button>
                        </router-link>
                        <router-link
                            v-slot="{ href, navigate }"
                            :to="{
                                name: 'account',
                                query: { mode: 'signup', redirect: route.fullPath },
                            }"
                            custom
                        >
                            <n-button tag="a" :href="href" type="primary" @click="navigate"
                                >注册</n-button
                            >
                        </router-link>
                    </template>
                </div>
            </div>
        </n-layout-header>
        <n-layout-content class="archive-content">
            <main class="archive-container">
                <router-view />
            </main>
        </n-layout-content>
    </n-layout>
</template>

<style scoped>
.archive-layout,
.archive-content {
    background: transparent;
}
/* Reading pages scroll with the viewport so their sidebars can stay sticky. */
.reading-layout,
.reading-layout .archive-content,
.reading-layout :deep(.n-layout-scroll-container) {
    overflow: visible;
}
.archive-header {
    background: var(--archive-surface);
}
.sticky-header .archive-header {
    position: sticky;
    top: 0;
    z-index: 5;
}
.archive-header-inner {
    display: flex;
    align-items: center;
    gap: 24px;
    min-height: 63px;
}
.archive-brand,
.archive-nav {
    display: flex;
    align-items: center;
    flex-shrink: 0;
}
.archive-brand {
    gap: 8px;
    color: var(--archive-text);
    font: 600 16px/24px var(--archive-title-font);
    text-decoration: none;
}
.archive-brand .n-icon {
    color: var(--archive-primary);
}
.archive-nav {
    gap: 16px;
}
.archive-nav a {
    display: inline-flex;
    align-items: center;
    min-height: 63px;
    padding-inline: 4px;
    border-bottom: 2px solid transparent;
    color: var(--archive-muted);
    font-weight: 600;
    text-decoration: none;
}
.archive-nav a.router-link-exact-active,
.archive-nav a.reading-active {
    border-color: var(--archive-primary);
    color: var(--archive-primary);
}
.archive-account {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-left: auto;
}
.account-avatar {
    display: flex;
    border-radius: 50%;
}
@media (max-width: 720px) {
    .archive-header-inner {
        flex-wrap: wrap;
        gap: 0 16px;
    }
    .archive-nav {
        order: 1;
        width: 100%;
        flex-wrap: wrap;
        gap: 0 4px;
    }
    .archive-nav a {
        min-height: 40px;
    }
}
</style>
