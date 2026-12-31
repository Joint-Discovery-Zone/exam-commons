<script setup lang="ts">
import { LockClosedOutline, MailOutline } from '@vicons/ionicons5'
import {
    NAlert,
    NButton,
    NDivider,
    NForm,
    NFormItem,
    NIcon,
    NInput,
    NInputOtp,
    NTabPane,
    NTabs,
    NTooltip,
} from 'naive-ui'
import type { InputInst } from 'naive-ui'
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import { auth, recovery, userEmail, userId } from '../../api/auth'
import AccountCaptcha from '../../components/account/AccountCaptcha.vue'
import { actionLabels, authErrorMessage } from '../../features/account/authMessages'
import SplitLayout from '../../layouts/SplitLayout.vue'

type Mode = 'login' | 'emailLogin' | 'signup' | 'forgot' | 'recover'
const route = useRoute()
const router = useRouter()
const mode = ref<Mode>('login')
const email = ref('')
const password = ref('')
const confirmation = ref('')
const minPasswordLength = 6
const newPasswordRules = {
    minlength: minPasswordLength,
    passwordrules: `minlength: ${minPasswordLength};`,
}
const emailCodeLength = 6
const code = ref<string[]>([])
const isDigit = (value: string) => /^[0-9]$/.test(value)
const busy = ref(false)
const verifyingCode = ref(false)
const codeFailed = ref(false)
const sentTo = ref('')
const cooldownKey = 'exam-commons:email-login-cooldown'
const resendDelay = 60
const sendAvailableAt = ref(Number(sessionStorage.getItem(cooldownKey)) || 0)
const secondsUntilSend = ref(0)
let cooldownTimer: number | undefined
let emailRevision = 0
const error = ref('')
const notice = ref('')
const turnstileSiteKey: string = import.meta.env.DEV
    ? import.meta.env.VITE_TURNSTILE_SITE_KEY?.trim() || ''
    : '0x4AAAAAAGzlE82uK4rVeuNd'
const emailSignIn = computed(() => mode.value === 'emailLogin')
const passwordRequired = computed(
    () => mode.value === 'login' || mode.value === 'signup' || mode.value === 'recover',
)
const captchaRequired = computed(() => Boolean(turnstileSiteKey) && mode.value !== 'recover')
const captchaToken = ref('')
const captcha = ref<InstanceType<typeof AccountCaptcha>>()
const emailReturnKey = 'exam-commons:email-return'
const linkFailed = computed(() => {
    const fragment = new URLSearchParams(route.hash.slice(1))
    return (
        route.query.error ||
        route.query.error_code ||
        fragment.has('error') ||
        fragment.has('error_code')
    )
})
const target = computed(() => {
    const requested = route.query.redirect ?? sessionStorage.getItem(emailReturnKey)
    if (typeof requested === 'string' && requested.startsWith('/') && !requested.startsWith('//')) {
        const resolved = router.resolve(requested)
        if (resolved.name && !['account', 'not-found'].includes(String(resolved.name)))
            return resolved.fullPath
    }
    return '/me'
})

async function finish() {
    const destination = target.value
    sessionStorage.removeItem(emailReturnKey)
    await router.replace(destination)
}

function updateCooldown() {
    secondsUntilSend.value = Math.max(0, Math.ceil((sendAvailableAt.value - Date.now()) / 1000))
    if (!secondsUntilSend.value) window.clearInterval(cooldownTimer)
}

function trackCooldown() {
    window.clearInterval(cooldownTimer)
    updateCooldown()
    if (secondsUntilSend.value) cooldownTimer = window.setInterval(updateCooldown, 1000)
}

onMounted(trackCooldown)
onUnmounted(() => window.clearInterval(cooldownTimer))

watch(
    [recovery, () => route.query.mode],
    ([active, requested]) => {
        if (active) changeMode('recover')
        else if (mode.value !== 'recover') changeMode(requested === 'signup' ? 'signup' : 'login')
    },
    { immediate: true },
)

watch(
    () => email.value.trim(),
    () => {
        emailRevision++
        sentTo.value = ''
        code.value = []
        if (emailSignIn.value) {
            codeFailed.value = false
            error.value = ''
            notice.value = ''
        }
    },
    { flush: 'sync' },
)

function changeMode(value: Mode) {
    if (value !== mode.value) captchaToken.value = ''
    mode.value = value
    password.value = ''
    confirmation.value = ''
    code.value = []
    codeFailed.value = false
    sentTo.value = ''
    notice.value = ''
    error.value = ''
}

function updateCode(value: string[]) {
    code.value = value
    if (codeFailed.value) {
        codeFailed.value = false
        error.value = ''
    }
}

async function verifyEmailCode(digits: string[]) {
    const address = email.value.trim()
    const token = digits.join('')
    if (
        !auth ||
        busy.value ||
        !emailSignIn.value ||
        !sentTo.value ||
        sentTo.value !== address ||
        token.length !== emailCodeLength
    )
        return

    const requestRevision = emailRevision
    busy.value = true
    verifyingCode.value = true
    error.value = ''
    notice.value = ''
    try {
        const { data, error: verifyError } = await auth.verifyOtp({
            email: address,
            token,
            type: 'email',
        })
        if (verifyError) throw verifyError
        if (!data.session) throw new Error('Email sign-in did not return a session')
        code.value = []
        await finish()
    } catch (cause) {
        if (requestRevision === emailRevision) {
            codeFailed.value = true
            error.value = authErrorMessage(cause, 'emailCode')
        }
    } finally {
        verifyingCode.value = false
        busy.value = false
    }
}

async function submit() {
    if (!auth || busy.value) return
    const action = mode.value
    if (action === 'emailLogin' && sendAvailableAt.value > Date.now()) return
    const address = email.value.trim()
    const requestRevision = emailRevision
    if (action !== 'recover' && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(address)) {
        error.value = '请输入有效的邮箱地址。'
        return
    }
    if (passwordRequired.value && !password.value) {
        error.value = '请输入密码。'
        return
    }
    if (
        (action === 'signup' || action === 'recover') &&
        password.value.length < minPasswordLength
    ) {
        error.value = `密码至少需要 ${minPasswordLength} 个字符。`
        return
    }
    if ((action === 'signup' || action === 'recover') && password.value !== confirmation.value) {
        error.value = '两次输入的密码不一致。'
        return
    }
    if (captchaRequired.value && !captchaToken.value) {
        error.value = '请先完成人机验证。'
        return
    }

    busy.value = true
    error.value = ''
    notice.value = ''
    const callback = new URL('/account', window.location.origin)
    const submittedCaptcha = captcha.value
    const captchaOptions = captchaRequired.value ? { captchaToken: captchaToken.value } : {}
    try {
        if (action === 'emailLogin') {
            const { error: sendError } = await auth.signInWithOtp({
                email: address,
                options: {
                    shouldCreateUser: false,
                    emailRedirectTo: callback.href,
                    ...captchaOptions,
                },
            })
            // Auth can return OTP_DISABLED when account creation is disallowed for an unknown email.
            if (
                sendError &&
                sendError.code !== 'otp_disabled' &&
                sendError.code !== 'user_not_found'
            ) {
                throw sendError
            }
            sendAvailableAt.value = Date.now() + resendDelay * 1000
            sessionStorage.setItem(cooldownKey, String(sendAvailableAt.value))
            trackCooldown()
            if (requestRevision !== emailRevision) return
            sessionStorage.setItem(emailReturnKey, target.value)
            sentTo.value = address
            code.value = []
            codeFailed.value = false
            notice.value = '如果此邮箱可用于登录，请查收邮件，点击登录链接或输入验证码。'
            return
        }
        if (action === 'forgot') {
            const result = await auth.resetPasswordForEmail(address, {
                redirectTo: callback.href,
                ...captchaOptions,
            })
            if (result.error) throw result.error
            sessionStorage.setItem(emailReturnKey, target.value)
            notice.value = '如果此邮箱已注册，你将收到密码重置邮件。'
            return
        }
        if (action === 'signup') {
            const result = await auth.signUp({
                email: address,
                password: password.value,
                options: { emailRedirectTo: callback.href, ...captchaOptions },
            })
            if (result.error) throw result.error
            if (!result.data.session) {
                sessionStorage.setItem(emailReturnKey, target.value)
                notice.value = '请查收确认邮件并打开链接，然后登录。'
                password.value = ''
                confirmation.value = ''
                return
            }
        } else if (action === 'recover') {
            const result = await auth.updateUser({ password: password.value })
            if (result.error) throw result.error
            recovery.value = false
        } else {
            const result = await auth.signInWithPassword({
                email: address,
                password: password.value,
                options: captchaOptions,
            })
            if (result.error) throw result.error
        }
        password.value = ''
        confirmation.value = ''
        await finish()
    } catch (cause) {
        if (action !== 'emailLogin' || requestRevision === emailRevision)
            error.value = authErrorMessage(cause, action)
    } finally {
        busy.value = false
        if (submittedCaptcha && submittedCaptcha === captcha.value) submittedCaptcha.reset()
    }
}
</script>

<template>
    <split-layout>
        <section class="account">
            <n-alert v-if="!auth" type="warning"
                >此环境尚未配置登录服务。你仍然可以浏览公开档案。</n-alert
            >
            <template v-else>
                <n-alert v-if="linkFailed" type="error">邮件链接不可用，请重新发起操作。</n-alert>
                <n-alert v-if="error" type="error">{{ error }}</n-alert>
                <n-alert v-if="notice" type="success">{{ notice }}</n-alert>
                <n-button v-if="userId && mode !== 'recover'" type="primary" @click="finish"
                    >继续访问</n-button
                >
                <template v-else>
                    <n-tabs
                        v-if="mode === 'login' || mode === 'signup' || emailSignIn"
                        :value="emailSignIn ? 'login' : mode"
                        @update:value="changeMode"
                    >
                        <n-tab-pane name="login" :disabled="busy"
                            ><template #tab>登录</template></n-tab-pane
                        >
                        <n-tab-pane name="signup" :disabled="busy"
                            ><template #tab>注册</template></n-tab-pane
                        >
                    </n-tabs>
                    <h2 v-else>{{ mode === 'forgot' ? '找回密码' : '设置新密码' }}</h2>
                    <n-form
                        :key="mode"
                        :id="`account-form-${mode}`"
                        method="post"
                        novalidate
                        @submit.prevent="submit"
                    >
                        <input
                            v-if="mode === 'recover' && userEmail"
                            id="account-recovery-username"
                            type="text"
                            name="username"
                            autocomplete="username"
                            :value="userEmail"
                            hidden
                        />
                        <n-form-item
                            v-if="mode !== 'recover'"
                            label="邮箱"
                            :label-props="{ for: 'account-email' }"
                        >
                            <n-input
                                v-model:value="email"
                                :input-props="{
                                    id: 'account-email',
                                    name: emailSignIn ? 'email' : 'username',
                                    autocomplete: emailSignIn ? 'email' : 'username',
                                    type: 'email',
                                }"
                                :disabled="busy && !emailSignIn"
                            />
                        </n-form-item>
                        <n-form-item
                            v-if="passwordRequired"
                            :label="
                                mode === 'signup'
                                    ? '设置密码'
                                    : mode === 'recover'
                                      ? '新密码'
                                      : '密码'
                            "
                            :label-props="{ for: 'account-password' }"
                        >
                            <div class="password-row">
                                <n-input
                                    v-model:value="password"
                                    type="password"
                                    show-password-on="click"
                                    :input-props="{
                                        id: 'account-password',
                                        name: mode === 'login' ? 'password' : 'new-password',
                                        autocomplete:
                                            mode === 'login' ? 'current-password' : 'new-password',
                                        ...(mode === 'login' ? {} : newPasswordRules),
                                    }"
                                    :disabled="busy"
                                />
                                <n-button
                                    v-if="mode === 'login'"
                                    text
                                    :disabled="busy"
                                    @click="changeMode('forgot')"
                                    >忘记密码？</n-button
                                >
                            </div>
                        </n-form-item>
                        <n-form-item
                            v-if="mode === 'signup' || mode === 'recover'"
                            :label="mode === 'recover' ? '确认新密码' : '确认密码'"
                            :label-props="{ for: 'account-confirm-password' }"
                        >
                            <n-input
                                v-model:value="confirmation"
                                type="password"
                                show-password-on="click"
                                :input-props="{
                                    id: 'account-confirm-password',
                                    name: 'confirm-password',
                                    autocomplete: 'new-password',
                                    ...newPasswordRules,
                                }"
                                :disabled="busy"
                            />
                        </n-form-item>
                        <n-form-item
                            v-if="emailSignIn"
                            label="邮箱验证码"
                            :label-props="{ for: 'account-email-code' }"
                        >
                            <div class="email-code-row" :aria-busy="verifyingCode">
                                <n-input-otp
                                    :value="code"
                                    :length="emailCodeLength"
                                    :allow-input="isDigit"
                                    :disabled="busy || !sentTo"
                                    v-bind="codeFailed ? { status: 'error' } : {}"
                                    size="large"
                                    :gap="4"
                                    @update:value="updateCode"
                                    @finish="verifyEmailCode"
                                >
                                    <template #default="{ index, ref: inputRef, ...input }">
                                        <n-input
                                            v-bind="input"
                                            :ref="
                                                (element) => {
                                                    if (element)
                                                        inputRef(element as unknown as InputInst)
                                                }
                                            "
                                            :input-props="{
                                                id:
                                                    index === 0
                                                        ? 'account-email-code'
                                                        : `account-email-code-${index + 1}`,
                                                'aria-label': `邮箱验证码第 ${index + 1} 位`,
                                                autocomplete: index === 0 ? 'one-time-code' : 'off',
                                                inputmode: 'numeric',
                                            }"
                                        />
                                    </template>
                                </n-input-otp>
                                <n-button
                                    text
                                    attr-type="submit"
                                    :loading="busy && !verifyingCode"
                                    :disabled="
                                        busy ||
                                        secondsUntilSend > 0 ||
                                        (captchaRequired && !captchaToken)
                                    "
                                >
                                    {{
                                        secondsUntilSend > 0
                                            ? `${secondsUntilSend} 秒后可发送`
                                            : sentTo
                                              ? '重新发送'
                                              : '发送'
                                    }}
                                </n-button>
                            </div>
                        </n-form-item>
                        <account-captcha
                            v-if="captchaRequired"
                            :key="mode"
                            ref="captcha"
                            v-model="captchaToken"
                            :site-key="turnstileSiteKey"
                            :action="mode"
                            :busy="busy"
                        />
                        <div v-if="!emailSignIn" class="account-actions">
                            <n-button
                                type="primary"
                                attr-type="submit"
                                :block="mode === 'login' || mode === 'signup'"
                                :loading="busy"
                                :disabled="busy || (captchaRequired && !captchaToken)"
                                >{{ actionLabels[mode] }}</n-button
                            >
                            <n-button
                                v-if="mode === 'forgot'"
                                text
                                :disabled="busy"
                                @click="changeMode('login')"
                                >返回登录</n-button
                            >
                        </div>
                    </n-form>
                    <div v-if="mode === 'login' || emailSignIn">
                        <n-divider class="login-divider">或</n-divider>
                        <div class="login-methods">
                            <n-tooltip>
                                <template #trigger>
                                    <n-button
                                        circle
                                        size="large"
                                        :aria-label="emailSignIn ? '使用密码登录' : '使用邮件登录'"
                                        :disabled="busy"
                                        @click="changeMode(emailSignIn ? 'login' : 'emailLogin')"
                                    >
                                        <template #icon>
                                            <n-icon
                                                :component="
                                                    emailSignIn ? LockClosedOutline : MailOutline
                                                "
                                                aria-hidden="true"
                                            />
                                        </template>
                                    </n-button>
                                </template>
                                {{ emailSignIn ? '使用密码登录' : '使用邮件登录' }}
                            </n-tooltip>
                        </div>
                    </div>
                </template>
            </template>
        </section>
    </split-layout>
</template>

<style scoped>
.account {
    display: grid;
    gap: 16px;
    width: min(100%, 420px);
    padding-block: 32px;
}
.account h2 {
    margin: 0;
    font-size: 18px;
}
.password-row {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
}
.password-row .n-input {
    flex: 1;
    min-width: 0;
}
.password-row .n-button {
    flex: none;
}
.email-code-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    width: 100%;
}
.email-code-row > * {
    flex: none;
}
.email-code-row .n-button {
    margin-inline-start: auto;
}
.account-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 12px 16px;
    align-items: center;
}
.login-divider {
    margin: 0 0 12px;
    color: var(--archive-muted);
}
.login-methods {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 12px;
}
</style>
