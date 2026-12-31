import type { components } from './schema'

export type VersionedKind = 'papers' | 'questions' | 'solutions'
export type Kind = VersionedKind | 'tags' | 'sources' | 'reviews' | 'question-relations' | 'assets'
export type PublicationStatus = 'DRAFT' | 'PUBLISHED' | 'WITHDRAWN'
export type QuestionType =
    | 'TRUE_FALSE'
    | 'SINGLE_CHOICE'
    | 'MULTIPLE_CHOICE'
    | 'FILL_BLANK'
    | 'SUBJECTIVE'
export type PaperKind = components['schemas']['PaperKind']
export type CourseTerm = components['schemas']['CourseTerm']

export interface QuestionOption {
    id: string
    label: string | null
    content: string | null
}

export interface QuestionNode {
    id: string
    content:
        | { kind: 'ATOMIC'; data: AtomicQuestion }
        | { kind: 'COMPOSITE'; data: CompositeQuestion }
        | null
}

export type AtomicQuestion = { stem: string | null; notes: string | null; tag_ids: string[] } & (
    | { type: 'SINGLE_CHOICE' | 'MULTIPLE_CHOICE'; options: QuestionOption[] }
    | { type: 'SUBJECTIVE' | 'FILL_BLANK' | 'TRUE_FALSE' }
)

export interface CompositeQuestion {
    stem: string | null
    notes: string | null
    subquestions: { label: string | null; node: QuestionNode }[]
}

export type OptionLayout = components['schemas']['OptionLayout']

export interface PaperItem {
    id: string
    number: string | null
    question_revision_id: string | null
    score: string | null
    notes: string | null
    node_scores: { question_node_id: string; score: string }[]
    option_layouts: {
        question_node_id: string
        options: { option_id: string; label: string | null }[]
    }[]
}

export interface PaperContent {
    name: string
    course_id: string
    kind: PaperKind
    duration: number | null
    body: string
    items: PaperItem[]
    notes: string | null
}

export interface Institution {
    id: string
    name: string
    created_at: string
    updated_at: string
}

export interface Department {
    id: string
    name: string
    institution_id: string
    created_at: string
    updated_at: string
}

export interface Course {
    id: string
    name: string
    department_id: string
    department_name: string
    institution_id: string
    institution_name: string
    code: string | null
    year: number | null
    term: CourseTerm | null
    created_at: string
    updated_at: string
}

export interface BlankAnswer {
    index: number
    accepted_answers: string[]
    notes: string | null
}

export type Answer =
    | { type: 'TRUE_FALSE'; data: { correct: boolean } }
    | { type: 'SINGLE_CHOICE'; data: { correct_option_id: string } }
    | { type: 'MULTIPLE_CHOICE'; data: { correct_option_ids: string[] } }
    | { type: 'FILL_BLANK'; data: { blanks: BlankAnswer[] } }
    | { type: 'SUBJECTIVE'; data: { content: string } }

export interface SolutionContent {
    title: string | null
    answer: Answer | null
    explanation: string | null
    notes: string | null
}

export interface RevisionFields {
    id: string
    version: number
    change_summary: string | null
    created_by: string
    created_at: string
}

export interface QuestionRevision extends RevisionFields {
    question_id: string
    content: QuestionNode
}

interface SourcedRevisionFields extends RevisionFields {
    source_ids: string[]
}

export interface SolutionRevision extends SourcedRevisionFields, SolutionContent {
    solution_id: string
}

export interface PaperRevision extends SourcedRevisionFields, PaperContent {
    paper_id: string
}

export type Revision = PaperRevision | QuestionRevision | SolutionRevision

export interface ArchiveRecord<R extends Revision = Revision> {
    id: string
    status: PublicationStatus
    current_revision_id: string
    current_revision: R
    question_revision_id?: string
    question_node_id?: string
}

export interface Profile {
    id: string
    created_at?: string
    username: string
    display_name: string | null
    avatar_id: string | null
    bio: string | null
    role: 'MEMBER' | 'REVIEWER' | 'ADMIN'
    status: 'ACTIVE' | 'DISABLED'
}

export interface Statistics {
    item_count: number
    collected_question_count: number
    missing_question_count: number
    collection_ratio: string | null
    total_score: string | null
    known_score: string | null
    collected_score: string | null
    score_conflicts: string[]
}

export type DataRecord = { id: string; created_at: string } & Record<string, unknown>

export type QuestionRelation = components['schemas']['RelationInput'] & {
    id: string
    created_at: string
    created_by: string
}

export interface RevisionContext {
    sources?: DataRecord[]
    reviews: DataRecord[]
    relations: QuestionRelation[]
    verification_status: Record<string, Record<string, string>>
    statistics?: Statistics
    item_scores?: Record<string, string | null>
    solutions?: ArchiveRecord<SolutionRevision>[]
    appearances?: components['schemas']['Appearance'][]
    course_ids?: string[]
    tag_ids?: string[]
    tags?: (DataRecord & { name: string })[]
}

export interface Contributions {
    counts: Record<string, number>
    objects: { id: string; kind: Kind }[]
    revisions: { id: string; object_id: string; kind: VersionedKind }[]
    public_days: Record<string, number>
}
