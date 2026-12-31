import { useMessage } from 'naive-ui'

export function useReadingCopy() {
    const message = useMessage()
    return async (text: string | Promise<string>, success = '已复制 Markdown') => {
        try {
            if (typeof text === 'string' || typeof ClipboardItem === 'undefined') {
                await navigator.clipboard.writeText(await text)
            } else {
                // Start the clipboard write in the click handler, even while content is loading.
                const content = text.then((value) => new Blob([value], { type: 'text/plain' }))
                const item = new ClipboardItem({ 'text/plain': content })
                await Promise.all([navigator.clipboard.write([item]), content])
            }
            message.success(success)
            return true
        } catch {
            await text // A failed load is reported by the caller, not as a clipboard error.
            message.error('无法访问剪贴板，请稍后重试。')
            return false
        }
    }
}
