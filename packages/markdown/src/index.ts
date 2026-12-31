import rehypeKatex from 'rehype-katex'
import rehypeSanitize, { defaultSchema } from 'rehype-sanitize'
import rehypeStringify from 'rehype-stringify'
import remarkGfm from 'remark-gfm'
import remarkMath from 'remark-math'
import remarkParse from 'remark-parse'
import remarkRehype from 'remark-rehype'
import { unified } from 'unified'

interface Node {
    type: string
    depth?: number | undefined
    value?: string | undefined
    alt?: string | null | undefined
    url?: string | undefined
    children?: Node[] | undefined
    position?:
        | { start: { offset?: number | undefined }; end: { offset?: number | undefined } }
        | undefined
    data?:
        | {
              hName?: string | undefined
              hProperties?: object | undefined
              hChildren?: unknown[] | undefined
          }
        | undefined
}

const asset = /^asset:([0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12})$/i
const exactBlank = /(?<!_)___(?!_)/g
const protectedNodes = new Set([
    'code',
    'inlineCode',
    'math',
    'inlineMath',
    'html',
    'link',
    'linkReference',
    'image',
    'imageReference',
    'definition',
])
const parser = unified().use(remarkParse).use(remarkGfm).use(remarkMath)

const paperItem = /^::question\{item="([0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12})"\}$/i

export interface PaperHeading {
    depth: number
    label: string
}

function headingText(node: Node): string {
    if (node.type === 'break') return ' '
    return node.children?.map(headingText).join('') ?? node.alt ?? node.value ?? ''
}

export function splitPaperBody(source: string) {
    const root = parser.parse(source) as Node
    const definitions: string[] = []
    function collectDefinitions(node: Node) {
        if (node.type === 'definition' && node.position) {
            definitions.push(source.slice(node.position.start.offset, node.position.end.offset))
        }
        node.children?.forEach(collectDefinitions)
    }
    collectDefinitions(root)
    const preamble = definitions.length ? definitions.join('\n\n') + '\n\n' : ''
    const parts: (
        | { markdown: string; renderSource: string; headings: PaperHeading[] }
        | { itemId: string }
    )[] = []
    let headings: PaperHeading[] = []
    function addMarkdown(start: number, end: number) {
        const markdown = source.slice(start, end)
        if (markdown.trim()) parts.push({ markdown, renderSource: preamble + markdown, headings })
        headings = []
    }
    let offset = 0
    for (const node of root.children ?? []) {
        if (node.type === 'heading' && node.depth !== undefined) {
            const label = headingText(node).replace(/\s+/g, ' ').trim()
            if (label) headings.push({ depth: node.depth, label })
        }
        if (node.type !== 'paragraph') continue
        const start = node.position?.start.offset
        const end = node.position?.end.offset
        if (start === undefined || end === undefined) continue
        const match = paperItem.exec(source.slice(start, end).trimEnd())
        if (!match?.[1] || !source.startsWith('::question', start)) continue
        addMarkdown(offset, start)
        parts.push({ itemId: match[1].toLowerCase() })
        offset = end
    }
    addMarkdown(offset, source.length)
    return parts
}

function replaceBlanks(source: string, replacement: () => string): string {
    const protectedRanges: [number, number][] = []
    function exclude(node: Node) {
        if (protectedNodes.has(node.type) && node.position) {
            protectedRanges.push([node.position.start.offset ?? 0, node.position.end.offset ?? 0])
        } else {
            node.children?.forEach(exclude)
        }
    }
    exclude(parser.parse(source))
    return source.replace(exactBlank, (match, offset: number) => {
        if (protectedRanges.some(([start, end]) => start < offset + 3 && end > offset)) return match
        const escapes = source.slice(0, offset).match(/\\+$/)?.[0].length ?? 0
        return escapes % 2 ? match : replacement()
    })
}

export function countBlanks(source: string): number {
    let count = 0
    replaceBlanks(source, () => {
        count++
        return ''
    })
    return count
}

function archiveSyntax(resolveAsset: (id: string) => string, marker: string | null) {
    return (root: Node) => {
        let blankIndex = 0
        function visit(node: Node) {
            if (node.type === 'inlineMath' && node.value !== undefined) {
                node.data = {
                    ...node.data,
                    hChildren: [{ type: 'text', value: `\\displaystyle ${node.value}` }],
                }
            }
            if (node.url) {
                const match = asset.exec(node.url)
                if (match?.[1]) node.url = resolveAsset(match[1].toLowerCase())
            }
            if (!node.children) return
            node.children = node.children.flatMap((child): Node[] => {
                if (!marker || child.type !== 'text' || !child.value?.includes(marker)) {
                    visit(child)
                    return [child]
                }
                return child.value.split(marker).flatMap((text, index): Node[] => {
                    const fragment: Node = { type: 'text', value: text }
                    if (!index) return [fragment]
                    return [
                        {
                            type: 'emphasis',
                            children: [{ type: 'text', value: '　　' }],
                            data: {
                                hName: 'span',
                                hProperties: {
                                    className: 'exam-blank',
                                    ariaLabel: `填空 ${++blankIndex}`,
                                },
                            },
                        },
                        fragment,
                    ]
                })
            })
        }
        visit(root)
    }
}

export function renderMarkdown(
    source: string,
    options: {
        blanks?: boolean | undefined
        interactive?: boolean
        resolveAsset?: (id: string) => string
    } = {},
): string {
    let marker = '\uE000'
    while (source.includes(marker)) marker += '\uE001'
    const content = options.blanks ? replaceBlanks(source, () => marker) : source
    return String(
        parser()
            .use(
                archiveSyntax,
                options.resolveAsset ?? ((id: string) => `/api/v1/assets/${id}/file`),
                options.blanks ? marker : null,
            )
            .use(remarkRehype)
            .use(rehypeSanitize, {
                ...defaultSchema,
                ...(options.interactive === false &&
                    defaultSchema.tagNames && {
                        tagNames: defaultSchema.tagNames.filter(
                            (tag) => tag !== 'a' && tag !== 'input',
                        ),
                    }),
                attributes: {
                    ...defaultSchema.attributes,
                    code: [['className', /^language-./, 'math-inline', 'math-display']],
                    span: [['className', 'exam-blank'], 'ariaLabel'],
                },
            })
            .use(rehypeKatex, { trust: false })
            .use(rehypeStringify)
            .processSync(content),
    )
}
