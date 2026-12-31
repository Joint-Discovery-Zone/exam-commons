import { createRouter, createWebHistory } from 'vue-router'

import { authReady, recovery, userId } from '../api/auth'
import ArchiveLayout from '../layouts/ArchiveLayout.vue'

const archiveSearchView = () => import('../views/archive/ArchiveSearchView.vue')
const paperView = () => import('../views/reading/PaperView.vue')

export const router = createRouter({
    history: createWebHistory(),
    scrollBehavior: (to, from, savedPosition) =>
        savedPosition ?? (to.path === from.path ? false : { top: 0 }),
    routes: [
        {
            path: '/',
            component: ArchiveLayout,
            children: [
                {
                    path: '',
                    redirect: (to) => {
                        const { tab, ...query } = to.query
                        return {
                            name: tab === 'questions' ? 'question-archive' : 'archive',
                            query,
                            hash: to.hash,
                        }
                    },
                },
                {
                    path: 'papers',
                    name: 'archive',
                    component: archiveSearchView,
                    props: { archiveType: 'papers' },
                },
                {
                    path: 'questions',
                    name: 'question-archive',
                    component: archiveSearchView,
                    props: { archiveType: 'questions' },
                },
                {
                    path: 'assignments',
                    name: 'assignment-archive',
                    component: archiveSearchView,
                    props: { archiveType: 'assignments' },
                },
                {
                    path: 'me/self-tests',
                    name: 'my-self-tests',
                    meta: { requiresAuth: true },
                    component: archiveSearchView,
                    props: { archiveType: 'self-tests' },
                },
                {
                    path: 'assignments/:assignmentId',
                    name: 'assignment',
                    component: paperView,
                },
                {
                    path: 'papers/:paperId',
                    name: 'paper',
                    component: paperView,
                },
                {
                    path: 'questions/:questionId',
                    name: 'question',
                    component: () => import('../views/reading/QuestionView.vue'),
                },
                {
                    path: 'me',
                    name: 'me',
                    beforeEnter: (to) =>
                        to.query.section === 'self-tests' ? { name: 'my-self-tests' } : undefined,
                    meta: { requiresAuth: true },
                    component: () => import('../views/account/PersonalView.vue'),
                },
                {
                    path: 'users/:username',
                    name: 'contributor',
                    component: () => import('../views/account/ContributorView.vue'),
                },
            ],
        },
        {
            path: '/me/self-tests/:selfTestId',
            component: () => import('../layouts/WorkspaceLayout.vue'),
            meta: { requiresAuth: true },
            children: [
                {
                    path: '',
                    name: 'self-test',
                    component: () => import('../views/exam/ExamView.vue'),
                },
                {
                    path: 'review',
                    name: 'self-test-review',
                    component: () => import('../views/exam/AttemptReviewView.vue'),
                },
            ],
        },
        {
            path: '/account',
            name: 'account',
            component: () => import('../views/account/AccountView.vue'),
        },
        {
            path: '/oauth/consent',
            name: 'oauth-consent',
            meta: { requiresAuth: true },
            component: () => import('../views/account/OAuthConsentView.vue'),
        },
        {
            path: '/:pathMatch(.*)*',
            name: 'not-found',
            component: () => import('../views/system/AccessResultView.vue'),
        },
    ],
})

router.beforeEach(async (to) => {
    await authReady
    if ((recovery.value && to.name !== 'account') || (to.meta.requiresAuth && !userId.value)) {
        return { name: 'account', query: { redirect: to.fullPath } }
    }
})
