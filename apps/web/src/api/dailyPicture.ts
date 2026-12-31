interface TideText {
    text?: string
}

interface TidePicture {
    date?: string
    pic_url?: string
    raw_pic?: string
    content?: Record<
        string,
        {
            quote?: TideText
            author?: TideText
            author_title?: TideText
            festival?: TideText
        }
    >
}

export async function loadDailyPicture(date: string, signal: AbortSignal) {
    const query = new URLSearchParams({ from: date, to: date })
    const response = await fetch(`/api/daily-picture?${query}`, {
        credentials: 'omit',
        signal: AbortSignal.any([signal, AbortSignal.timeout(6000)]),
    })
    if (!response.ok) throw new Error('Daily picture unavailable')
    const data: unknown = await response.json()
    if (!Array.isArray(data)) return null
    const picture = (data as TidePicture[]).find((item) => item?.date === date)
    if (!picture) return null

    const image = [picture.pic_url, picture.raw_pic].find(
        (url) => typeof url === 'string' && url.startsWith('https://'),
    )
    const copy = picture.content?.['zh-Hans']
    return {
        image,
        quote: copy?.quote?.text,
        author: [copy?.author?.text, copy?.author_title?.text].filter(Boolean).join(' · '),
        festival: copy?.festival?.text,
    }
}
