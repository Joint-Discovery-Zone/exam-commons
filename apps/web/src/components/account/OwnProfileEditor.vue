<script setup lang="ts">
import {
    NAlert,
    NAvatar,
    NButton,
    NCard,
    NForm,
    NFormItem,
    NInput,
    NSkeleton,
    useMessage,
} from 'naive-ui'
import { computed, onMounted, ref, shallowRef, watch } from 'vue'

import { ApiError, type Profile } from 'exam-commons-api-client'

import { archiveApi, readerApi } from '../../api/archive'
import { userId } from '../../api/auth'
import { loadOwnProfile, ownProfile, setOwnProfile } from '../../api/ownProfile'
import { registerFile, type FileUpload } from '../../api/submission'

const message = useMessage()
const username = ref('')
const displayName = ref('')
const bio = ref('')
const avatarId = ref<string | null>(null)
const avatarUpload = shallowRef<FileUpload & { assetId?: string }>()
const avatarPreview = ref('')
const avatarInput = ref<HTMLInputElement>()
const avatarTypes = ['image/jpeg', 'image/png', 'image/gif', 'image/webp']
const avatarSrc = computed(
    () => avatarPreview.value || (avatarId.value ? archiveApi.assetUrl(avatarId.value) : undefined),
)
const initial = computed(() => [...(displayName.value.trim() || username.value || '我')][0])
const error = ref('')
const loading = ref(false)
const unavailable = ref(false)
const saving = ref(false)

async function initialize() {
    const owner = userId.value
    if (!owner) return
    loading.value = true
    unavailable.value = false
    error.value = ''
    try {
        const profile = ownProfile.value ?? (await loadOwnProfile())
        if (owner !== userId.value) return
        username.value = profile.username
        displayName.value = profile.display_name ?? ''
        bio.value = profile.bio ?? ''
        avatarId.value = profile.avatar_id
    } catch {
        unavailable.value = true
    } finally {
        loading.value = false
    }
}

onMounted(initialize)

watch(
    avatarUpload,
    (upload, _, cleanup) => {
        avatarPreview.value = ''
        if (!upload) return
        const url = URL.createObjectURL(upload.file)
        avatarPreview.value = url
        cleanup(() => URL.revokeObjectURL(url))
    },
    { flush: 'sync' },
)

function selectAvatar(event: Event) {
    const input = event.currentTarget as HTMLInputElement
    const file = input.files?.[0]
    input.value = ''
    if (!file || saving.value) return
    if (!avatarTypes.includes(file.type) || file.size === 0 || file.size > 5 * 1024 * 1024) {
        error.value = '请选择不超过 5 MiB 的 JPEG、PNG、GIF 或 WebP 图片。'
        return
    }
    error.value = ''
    avatarUpload.value = { file }
}

function removeAvatar() {
    avatarUpload.value = undefined
    avatarId.value = null
    error.value = ''
}

async function save() {
    const profile = ownProfile.value
    if (!profile || saving.value || profile.id !== userId.value) return
    const handle = username.value.trim().toLowerCase()
    if (
        handle !== profile.username &&
        (!/^[a-z0-9_-]{3,32}$/.test(handle) || handle.startsWith('user-'))
    ) {
        error.value = '用户名须为 3–32 位字母、数字、下划线或连字符，且不能以 user- 开头。'
        return
    }
    saving.value = true
    error.value = ''
    const upload = avatarUpload.value
    const isActive = () => profile.id === userId.value
    try {
        if (upload && !upload.assetId) {
            upload.assetId = (await registerFile(upload, 'PUBLIC', true, isActive)).id
        }
        if (!isActive()) return
        const saved = await readerApi.put<Profile>('users/me', {
            username: handle,
            display_name: displayName.value.trim() || null,
            bio: bio.value.trim() || null,
            avatar_id: upload?.assetId ?? avatarId.value,
        })
        if (!isActive()) return
        setOwnProfile(saved)
        username.value = saved.username
        displayName.value = saved.display_name ?? ''
        bio.value = saved.bio ?? ''
        avatarId.value = saved.avatar_id
        avatarUpload.value = undefined
        message.success('资料已更新')
    } catch (cause) {
        if (!isActive()) return
        if (upload && !upload.assetId) {
            error.value = '头像上传失败，请稍后重试。'
        } else if (cause instanceof ApiError && cause.status === 409) {
            error.value = '该用户名已被占用，请换一个用户名。'
        } else {
            error.value = '暂时无法保存资料，请稍后重试。'
        }
    } finally {
        saving.value = false
    }
}
</script>

<template>
    <n-card class="profile-editor">
        <n-skeleton v-if="loading" text :repeat="3" />
        <n-alert v-else-if="unavailable" type="error"
            >暂时无法读取资料。<n-button text @click="initialize">重试</n-button></n-alert
        >
        <template v-else>
            <n-alert v-if="error" type="error">{{ error }}</n-alert>
            <n-form class="profile-form" :disabled="saving" @submit.prevent="save">
                <n-form-item label="公开头像">
                    <div class="avatar-setting">
                        <n-avatar round :size="64" v-bind="avatarSrc ? { src: avatarSrc } : {}">
                            <template v-if="!avatarSrc" #default>{{ initial }}</template>
                            <template #fallback>{{ initial }}</template>
                        </n-avatar>
                        <div>
                            <div class="avatar-actions">
                                <input
                                    ref="avatarInput"
                                    type="file"
                                    hidden
                                    :accept="avatarTypes.join(',')"
                                    :disabled="saving"
                                    @change="selectAvatar"
                                />
                                <n-button :disabled="saving" @click="avatarInput?.click()"
                                    >选择头像</n-button
                                >
                                <n-button
                                    v-if="avatarUpload || avatarId"
                                    :disabled="saving"
                                    @click="removeAvatar"
                                    >移除头像</n-button
                                >
                            </div>
                            <p>支持 JPEG、PNG、GIF、WebP，不超过 5 MiB。头像将在公开主页展示。</p>
                        </div>
                    </div>
                </n-form-item>
                <n-form-item label="用户名" label-for="profile-username">
                    <n-input v-model:value="username" :input-props="{ id: 'profile-username' }" />
                    <template #feedback>更改用户名后，公开主页的地址也会改变。</template>
                </n-form-item>
                <n-form-item label="公开署名（昵称）" label-for="profile-display-name"
                    ><n-input
                        v-model:value="displayName"
                        :input-props="{ id: 'profile-display-name' }"
                /></n-form-item>
                <n-form-item label="个人简介" label-for="profile-bio"
                    ><n-input
                        v-model:value="bio"
                        type="textarea"
                        :input-props="{ id: 'profile-bio' }"
                /></n-form-item>
                <n-button type="primary" attr-type="submit" :loading="saving" :disabled="saving"
                    >保存资料</n-button
                >
            </n-form>
        </template>
    </n-card>
</template>

<style scoped>
.profile-form {
    max-width: 560px;
}
.profile-editor .n-alert {
    margin-bottom: 16px;
}
.avatar-setting {
    display: flex;
    align-items: center;
    gap: 16px;
}
.avatar-setting .n-avatar {
    flex: none;
}
.avatar-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
}
.avatar-setting p {
    margin: 8px 0 0;
    color: var(--archive-muted);
}
</style>
