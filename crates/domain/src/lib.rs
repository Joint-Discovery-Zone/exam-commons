use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

mod rules;
pub use rules::*;

macro_rules! enumeration {
    ($name:ident { $($variant:ident),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, ToSchema)]
        #[serde(rename_all = "SCREAMING_SNAKE_CASE")]
        pub enum $name { $($variant),+ }
    };
}

enumeration!(PublicationStatus {
    Draft,
    Published,
    Withdrawn
});
enumeration!(PaperKind {
    Midterm,
    Final,
    Other
});
enumeration!(AccessLevel {
    Public,
    Registered,
    Reviewer,
    Private
});
enumeration!(TargetType {
    QuestionRevision,
    QuestionNode,
    PaperRevision,
    PaperItem,
    Assignment,
    SolutionRevision,
    QuestionRelation,
    Source
});
enumeration!(ClaimType {
    Authenticity,
    ExamOccurrence,
    PaperOccurrence,
    Transcription,
    ContentCompleteness,
    Structure,
    StructureCompleteness,
    Metadata,
    Numbering,
    Score,
    OptionLayout,
    AnswerOrigin,
    AnswerCorrectness,
    ExplanationCorrectness,
    Tagging,
    QuestionRelation,
    Permission,
    Other
});
enumeration!(ReviewResult {
    Approved,
    Rejected,
    NeedsRevision,
    Inconclusive
});
enumeration!(RelationType {
    Duplicate,
    Equivalent,
    Variant,
    SameMethod,
    Generalization,
    Specialization,
    Related
});
enumeration!(Role {
    Member,
    Reviewer,
    Admin
});
enumeration!(UserStatus { Active, Disabled });

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct QuestionNode {
    pub id: Uuid,
    #[schema(no_recursion)]
    pub content: Option<QuestionContent>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", content = "data", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum QuestionContent {
    Atomic(AtomicQuestion),
    Composite(CompositeQuestion),
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AtomicQuestion {
    #[serde(flatten)]
    pub response: ResponseType,
    pub stem: Option<String>,
    #[serde(default)]
    pub tag_ids: Vec<Uuid>,
    pub notes: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE", deny_unknown_fields)]
pub enum ResponseType {
    SingleChoice { options: Vec<QuestionOption> },
    TrueFalse {},
    MultipleChoice { options: Vec<QuestionOption> },
    FillBlank,
    Subjective,
}

impl ResponseType {
    pub fn options(&self) -> Option<&[QuestionOption]> {
        match self {
            Self::SingleChoice { options } | Self::MultipleChoice { options } => Some(options),
            _ => None,
        }
    }
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct QuestionOption {
    pub id: Uuid,
    pub label: Option<String>,
    pub content: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CompositeQuestion {
    pub stem: Option<String>,
    #[schema(min_items = 1)]
    pub subquestions: Vec<SubQuestion>,
    pub notes: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SubQuestion {
    pub label: Option<String>,
    pub node: QuestionNode,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SolutionContent {
    pub title: Option<String>,
    pub answer: Option<Answer>,
    pub explanation: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(
    tag = "type",
    content = "data",
    rename_all = "SCREAMING_SNAKE_CASE",
    deny_unknown_fields
)]
pub enum Answer {
    SingleChoice { correct_option_id: Uuid },
    TrueFalse { correct: bool },
    MultipleChoice { correct_option_ids: Vec<Uuid> },
    FillBlank { blanks: Vec<BlankAnswer> },
    Subjective { content: String },
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BlankAnswer {
    pub index: usize,
    /// One or more exact plain-text alternatives for this blank.
    pub accepted_answers: Vec<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PaperContent {
    pub name: String,
    pub kind: PaperKind,
    pub course_id: Uuid,
    pub duration: Option<u16>,
    /// Markdown containing a standalone ::question{item="UUID"} paragraph for each item.
    pub body: String,
    /// Returned in body order.
    pub items: Vec<PaperItem>,
    pub notes: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub enum CourseTerm {
    Spring,
    Fall,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CourseInput {
    pub name: String,
    pub department_id: Uuid,
    pub code: Option<String>,
    #[schema(minimum = 1000, maximum = 9999)]
    pub year: Option<i32>,
    pub term: Option<CourseTerm>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct InstitutionInput {
    pub name: String,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DepartmentInput {
    pub name: String,
    pub institution_id: Uuid,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PaperItem {
    /// ID used in the body. The server assigns a new ID when saving each revision.
    pub id: Uuid,
    pub number: Option<String>,
    pub question_revision_id: Option<Uuid>,
    pub score: Option<Decimal>,
    #[serde(default)]
    pub node_scores: Vec<NodeScore>,
    #[serde(default)]
    pub option_layouts: Vec<OptionLayout>,
    pub notes: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NodeScore {
    pub question_node_id: Uuid,
    pub score: Decimal,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct OptionLayout {
    pub question_node_id: Uuid,
    pub options: Vec<OptionPlacement>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct OptionPlacement {
    pub option_id: Uuid,
    pub label: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TagInput {
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub description: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceInput {
    pub name: String,
    pub description: Option<String>,
    #[serde(default)]
    pub asset_ids: Vec<Uuid>,
    pub access_level: AccessLevel,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TargetRef {
    pub r#type: TargetType,
    pub target_id: Uuid,
    pub question_revision_id: Option<Uuid>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewInput {
    pub target: TargetRef,
    pub claim_type: ClaimType,
    pub result: ReviewResult,
    pub comment: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RelationInput {
    pub source_question_revision_id: Uuid,
    pub source_question_node_id: Option<Uuid>,
    pub target_question_revision_id: Uuid,
    pub target_question_node_id: Option<Uuid>,
    pub r#type: RelationType,
    pub description: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AssetInput {
    pub filename: String,
    pub mime_type: String,
    pub size: u64,
    pub sha256: String,
    pub derived_from_id: Option<Uuid>,
    pub access_level: AccessLevel,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ExternalAssetInput {
    #[schema(format = "uri")]
    pub url: String,
    pub access_level: AccessLevel,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfileInput {
    pub username: String,
    pub display_name: Option<String>,
    pub avatar_id: Option<Uuid>,
    pub bio: Option<String>,
}
