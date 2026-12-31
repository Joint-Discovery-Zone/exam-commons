import { onMounted, onUnmounted, ref, watch } from 'vue'

export function useVisibleQuestion(
    anchors: () => string[],
    offset: () => number,
    preferred: () => string,
    visible: () => boolean = () => true,
) {
    const current = ref('')
    let frame = 0

    function update() {
        frame = 0
        if (!visible()) return
        const line = offset() + 1
        const atEnd =
            window.scrollY > 0 &&
            window.scrollY + window.innerHeight >= document.documentElement.scrollHeight - 2
        let active = ''
        let previous = ''
        for (const id of anchors()) {
            const rect = document.getElementById(id)?.getBoundingClientRect()
            if (!rect || !rect.height) continue
            if (rect.top <= line) {
                previous = id
                if (rect.bottom > line) active = id
            }
            if (rect.bottom > line && rect.top < window.innerHeight) {
                if (!active) active = id
                if (atEnd && id === preferred()) {
                    current.value = id
                    return
                }
            }
            if (rect.top >= window.innerHeight || (rect.top > line && !atEnd)) break
        }
        current.value = active || previous
    }

    function schedule() {
        if (!frame) frame = requestAnimationFrame(update)
    }

    watch([anchors, preferred, visible], schedule, { flush: 'post' })
    onMounted(() => {
        schedule()
        window.addEventListener('scroll', schedule, { passive: true })
        window.addEventListener('resize', schedule)
    })
    onUnmounted(() => {
        window.removeEventListener('scroll', schedule)
        window.removeEventListener('resize', schedule)
        cancelAnimationFrame(frame)
    })

    return current
}
