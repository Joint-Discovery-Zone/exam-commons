<script setup lang="ts">
import { NTag } from 'naive-ui'

import type { PublicationStatus } from 'exam-commons-api-client'

defineProps<{ status: PublicationStatus }>()

const labels = { DRAFT: '草稿', PUBLISHED: '已发布', WITHDRAWN: '已撤回' }
const types = { DRAFT: 'warning', PUBLISHED: 'success', WITHDRAWN: 'default' } as const
</script>

<template>
    <n-tag size="small" :type="types[status]" :bordered="false">{{ labels[status] }}</n-tag>
</template>
