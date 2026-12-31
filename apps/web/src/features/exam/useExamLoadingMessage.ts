import { useMessage } from 'naive-ui'
import type { MessageReactive } from 'naive-ui'
import { h, nextTick, onBeforeUnmount, watch } from 'vue'

export function useExamLoadingMessage(activity: () => string) {
    const message = useMessage()
    let loadingMessage: MessageReactive | undefined

    function dismiss() {
        const currentMessage = loadingMessage
        loadingMessage = undefined
        // The provider may not have mounted the message yet when a request settles.
        if (currentMessage) void nextTick(() => currentMessage.destroy())
    }

    watch(
        activity,
        (text) => {
            if (!text) {
                dismiss()
                return
            }
            const content = () => h('span', { role: 'status' }, text)
            if (loadingMessage) loadingMessage.content = content
            else loadingMessage = message.loading(content, { duration: 0 })
        },
        { immediate: true },
    )

    onBeforeUnmount(dismiss)
}
