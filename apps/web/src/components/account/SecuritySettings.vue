<script setup lang="ts">
import { isAuthError } from '@supabase/supabase-js'
import { NAlert, NButton, NCard, NForm, NFormItem, NInput } from 'naive-ui'
import { ref } from 'vue'

import { auth, userEmail, userId } from '../../api/auth'
import { authErrorMessage } from '../../features/account/authMessages'

const busy = ref<'email' | 'password' | 'reauthenticate' | 'otherSessions'>()
const email = ref('')
const emailError = ref('')
const emailNotice = ref('')
const currentPassword = ref('')
const needsCurrentPassword = ref(false)
const minPasswordLength = 6
const newPasswordRules = {
    minlength: minPasswordLength,
    passwordrules: `minlength: ${minPasswordLength};`,
}
const password = ref('')
const confirmation = ref('')
const nonce = ref('')
const needsNonce = ref(false)
const passwordError = ref('')
const passwordNotice = ref('')
const sessionsError = ref('')
const sessionsNotice = ref('')

async function signOutOtherSessions() {
    if (!auth || !userId.value || busy.value) return
    busy.value = 'otherSessions'
    sessionsError.value = ''
    sessionsNotice.value = ''
    try {
        const { error } = await auth.signOut({ scope: 'others' })
        if (error) throw error
        sessionsNotice.value = '其他会话已退出，当前会话保持登录。'
    } catch (cause) {
        sessionsError.value = authErrorMessage(cause, 'otherSessions')
    } finally {
        busy.value = undefined
    }
}

async function changeEmail() {
    if (!auth || !userId.value || busy.value) return
    emailError.value = ''
    emailNotice.value = ''
    const address = email.value.trim().toLowerCase()
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(address)) {
        emailError.value = '请输入有效的新邮箱地址。'
        return
    }
    if (address === userEmail.value?.toLowerCase()) {
        emailError.value = '新邮箱不能与当前登录邮箱相同。'
        return
    }

    busy.value = 'email'
    try {
        const emailRedirectTo = new URL('/account', window.location.origin).href
        const { data, error } = await auth.updateUser({ email: address }, { emailRedirectTo })
        if (error) throw error
        email.value = ''
        emailNotice.value =
            data.user?.email?.toLowerCase() === address
                ? '登录邮箱已更新。'
                : '请查收新旧邮箱中的确认邮件，按邮件提示完成更改。'
    } catch (cause) {
        emailError.value = authErrorMessage(cause, 'email')
    } finally {
        busy.value = undefined
    }
}

async function sendCode() {
    if (!auth || !userId.value || busy.value) return
    busy.value = 'reauthenticate'
    passwordError.value = ''
    passwordNotice.value = ''
    try {
        const { error } = await auth.reauthenticate()
        if (error) throw error
        nonce.value = ''
        passwordNotice.value = '验证码已发送至登录邮箱。'
    } catch (cause) {
        passwordError.value = authErrorMessage(cause, 'reauthenticate')
    } finally {
        busy.value = undefined
    }
}

async function changePassword() {
    if (!auth || !userId.value || busy.value) return
    passwordError.value = ''
    passwordNotice.value = ''
    if (needsCurrentPassword.value && !currentPassword.value) {
        passwordError.value = '请输入当前密码。'
        return
    }
    if (password.value.length < minPasswordLength) {
        passwordError.value = `密码至少需要 ${minPasswordLength} 个字符。`
        return
    }
    if (password.value !== confirmation.value) {
        passwordError.value = '两次输入的新密码不一致。'
        return
    }
    const code = nonce.value.trim()
    if (needsNonce.value && !code) {
        passwordError.value = '请发送并填写验证码。'
        return
    }

    busy.value = 'password'
    try {
        const { error } = await auth.updateUser({
            password: password.value,
            ...(needsCurrentPassword.value ? { current_password: currentPassword.value } : {}),
            ...(code ? { nonce: code } : {}),
        })
        if (error) throw error
        password.value = ''
        confirmation.value = ''
        currentPassword.value = ''
        nonce.value = ''
        needsNonce.value = false
        passwordNotice.value = '密码已更新。'
    } catch (cause) {
        if (isAuthError(cause)) {
            if (cause.code === 'reauthentication_needed' || cause.code === 'reauth_nonce_missing')
                needsNonce.value = true
            if (
                cause.code === 'current_password_required' ||
                cause.code === 'current_password_mismatch'
            ) {
                needsCurrentPassword.value = true
                currentPassword.value = ''
            }
        }
        passwordError.value = authErrorMessage(cause, 'password')
    } finally {
        busy.value = undefined
    }
}
</script>

<template>
    <n-card title="登录邮箱">
        <p v-if="userEmail" class="current-email">当前邮箱：{{ userEmail }}</p>
        <n-alert v-if="emailError" type="error">{{ emailError }}</n-alert>
        <n-alert v-else-if="emailNotice" type="success" role="status">{{ emailNotice }}</n-alert>
        <n-form
            id="security-email-form"
            method="post"
            :disabled="!!busy"
            @submit.prevent="changeEmail"
        >
            <n-form-item label="新邮箱" :label-props="{ for: 'security-email' }">
                <n-input
                    v-model:value="email"
                    :input-props="{
                        id: 'security-email',
                        name: 'new-email',
                        type: 'email',
                        autocomplete: 'email',
                    }"
                />
            </n-form-item>
            <n-button
                type="primary"
                attr-type="submit"
                :loading="busy === 'email'"
                :disabled="!!busy"
                >更改邮箱</n-button
            >
        </n-form>
    </n-card>

    <n-card title="登录密码">
        <n-alert v-if="passwordError" type="error">{{ passwordError }}</n-alert>
        <n-alert v-else-if="passwordNotice" type="success" role="status">{{
            passwordNotice
        }}</n-alert>
        <n-form
            id="security-password-form"
            method="post"
            novalidate
            :disabled="!!busy"
            @submit.prevent="changePassword"
        >
            <input
                v-if="userEmail"
                id="security-password-username"
                type="text"
                name="username"
                autocomplete="username"
                :value="userEmail"
                hidden
            />
            <n-form-item
                v-show="needsCurrentPassword"
                label="当前密码"
                :label-props="{ for: 'security-current-password' }"
            >
                <n-input
                    v-model:value="currentPassword"
                    type="password"
                    show-password-on="click"
                    :disabled="!!busy || !needsCurrentPassword"
                    :input-props="{
                        id: 'security-current-password',
                        name: 'current-password',
                        autocomplete: 'current-password',
                    }"
                />
            </n-form-item>
            <n-form-item label="新密码" :label-props="{ for: 'security-password' }">
                <n-input
                    v-model:value="password"
                    type="password"
                    show-password-on="click"
                    :input-props="{
                        id: 'security-password',
                        name: 'new-password',
                        autocomplete: 'new-password',
                        ...newPasswordRules,
                    }"
                />
            </n-form-item>
            <n-form-item label="确认新密码" :label-props="{ for: 'security-confirm-password' }">
                <n-input
                    v-model:value="confirmation"
                    type="password"
                    show-password-on="click"
                    :input-props="{
                        id: 'security-confirm-password',
                        name: 'confirm-password',
                        autocomplete: 'new-password',
                        ...newPasswordRules,
                    }"
                />
            </n-form-item>
            <n-form-item
                v-show="needsNonce"
                label="邮箱验证码"
                :label-props="{ for: 'security-nonce' }"
            >
                <div class="verification">
                    <n-input
                        v-model:value="nonce"
                        :disabled="!!busy || !needsNonce"
                        :input-props="{
                            id: 'security-nonce',
                            name: 'verification-code',
                            autocomplete: 'one-time-code',
                            inputmode: 'numeric',
                        }"
                    />
                    <n-button
                        :loading="busy === 'reauthenticate'"
                        :disabled="!!busy"
                        @click="sendCode"
                        >发送验证码</n-button
                    >
                </div>
            </n-form-item>
            <n-button
                type="primary"
                attr-type="submit"
                :loading="busy === 'password'"
                :disabled="!!busy"
                >更改密码</n-button
            >
        </n-form>
    </n-card>
    <n-card title="登录会话">
        <p class="session-description">退出其他设备和浏览器上的会话，保留当前会话。</p>
        <n-alert v-if="sessionsError" type="error">{{ sessionsError }}</n-alert>
        <n-alert v-else-if="sessionsNotice" type="success" role="status">{{
            sessionsNotice
        }}</n-alert>
        <n-button
            :loading="busy === 'otherSessions'"
            :disabled="!!busy"
            @click="signOutOtherSessions"
            >退出其他设备</n-button
        >
    </n-card>
</template>

<style scoped>
.current-email,
.session-description {
    margin: 0 0 12px;
    color: var(--archive-muted);
    overflow-wrap: anywhere;
}
.n-form {
    max-width: 560px;
}
.n-alert {
    margin-bottom: 16px;
}
.verification {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
}
.verification .n-input {
    min-width: 0;
}
</style>
