use super::*;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use chrono::{DateTime, Utc};
use exam_commons_domain::{
    Answer, AtomicQuestion, NodeScore, OptionLayout, OptionPlacement, QuestionContent,
    QuestionNode, ResponseType, SolutionContent, blank_count, paper_item_references, require,
    unique,
};
use rand::seq::SliceRandom;
use rust_decimal::{Decimal, prelude::ToPrimitive};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, types::Json as DbJson};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SelfTestInput {
    pub(crate) name: String,
    pub(crate) course_id: Uuid,
    pub(crate) body: Option<String>,
    /// Shuffle choice options once when creating the self-test.
    #[serde(default = "shuffle_by_default")]
    #[schema(default = true)]
    pub(crate) shuffle_options: bool,
    #[schema(min_items = 1)]
    pub(crate) items: Vec<SelfTestItemInput>,
}

fn shuffle_by_default() -> bool {
    true
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SelfTestItemInput {
    pub(crate) id: Option<Uuid>,
    pub(crate) number: Option<String>,
    pub(crate) question_revision_id: Uuid,
    pub(crate) score: Option<String>,
    #[serde(default)]
    pub(crate) node_scores: Vec<NodeScore>,
}

#[derive(Serialize, sqlx::FromRow, ToSchema)]
pub struct SelfTestItem {
    pub(crate) id: Uuid,
    #[schema(required = true)]
    pub(crate) number: Option<String>,
    pub(crate) question_revision_id: Uuid,
    #[schema(required = true)]
    pub(crate) score: Option<String>,
    #[schema(value_type = Vec<NodeScore>)]
    pub(crate) node_scores: DbJson<Vec<NodeScore>>,
    #[schema(value_type = Vec<OptionLayout>)]
    pub(crate) option_layouts: DbJson<Vec<OptionLayout>>,
}

#[derive(Clone, Deserialize, Serialize, ToSchema)]
#[serde(untagged)]
pub enum ResponseValue {
    TrueFalse(bool),
    Options(Vec<Uuid>),
    Blanks(BTreeMap<String, String>),
    Text(String),
}

#[derive(Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ResponseAnswer {
    pub(crate) item_id: Uuid,
    pub(crate) question_node_id: Uuid,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    #[schema(required = true)]
    pub(crate) answer: Option<ResponseValue>,
}

#[derive(Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SelfTestItemMark {
    item_id: Uuid,
    marked: bool,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct GradeInput {
    pub(crate) item_id: Uuid,
    pub(crate) question_node_id: Uuid,
    #[schema(minimum = 0, maximum = 100)]
    pub(crate) score: u8,
    /// May be omitted for fill-in-the-blank questions.
    pub(crate) feedback: Option<String>,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GradeStatus {
    AutoGraded,
    Pending,
    AgentGraded,
}

#[derive(Clone, Copy, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PendingReason {
    Subjective,
    ConflictingReferences,
    MissingReference,
    NotComparable,
}

#[derive(Deserialize, Serialize, ToSchema)]
pub struct GradeResult {
    pub(crate) item_id: Uuid,
    pub(crate) question_node_id: Uuid,
    pub(crate) status: GradeStatus,
    #[schema(required = true)]
    pub(crate) pending_reason: Option<PendingReason>,
    #[schema(required = true, minimum = 0, maximum = 100)]
    score: Option<u8>,
    #[schema(required = true)]
    feedback: Option<String>,
    pub(crate) reference_revision_ids: Vec<Uuid>,
}

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct SelfTest {
    pub(crate) id: Uuid,
    pub(crate) course_id: Uuid,
    name: String,
    created_at: DateTime<Utc>,
    pub(crate) submitted_at: Option<DateTime<Utc>>,
    pub(crate) answers: DbJson<Vec<ResponseAnswer>>,
    pub(crate) marked_item_ids: Vec<Uuid>,
    pub(crate) grades: DbJson<Vec<GradeResult>>,
    #[serde(skip)]
    body: String,
}

#[derive(Deserialize)]
pub struct Filters {
    q: Option<String>,
    institution_id: Option<Uuid>,
    department_id: Option<Uuid>,
    course_id: Option<Uuid>,
    periods: Option<String>,
    submitted: Option<bool>,
    offset: Option<i64>,
    limit: Option<i64>,
}

pub(crate) const SUBMITTED: ApiError =
    ApiError(StatusCode::CONFLICT, "Self-test is already submitted");
pub(crate) const NOT_SUBMITTED: ApiError =
    ApiError(StatusCode::CONFLICT, "Submit the self-test first");

pub(crate) async fn load(
    db: &mut PgConnection,
    user: Uuid,
    id: Uuid,
    lock: bool,
) -> Result<SelfTest> {
    let query = if lock {
        "select * from archive.self_tests where created_by=$1 and id=$2 for update"
    } else {
        "select * from archive.self_tests where created_by=$1 and id=$2"
    };
    sqlx::query_as(query)
        .bind(user)
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(NOT_FOUND)
}

pub(crate) async fn items(db: &mut PgConnection, id: Uuid) -> Result<Vec<SelfTestItem>> {
    Ok(sqlx::query_as(
        "select id, number, question_revision_id, score::text as score, node_scores, option_layouts
         from archive.self_test_items
         where self_test_id=$1 order by position",
    )
    .bind(id)
    .fetch_all(db)
    .await?)
}

fn remove_notes(question: &mut QuestionNode) {
    match &mut question.content {
        Some(QuestionContent::Atomic(node)) => node.notes = None,
        Some(QuestionContent::Composite(node)) => {
            node.notes = None;
            for child in &mut node.subquestions {
                remove_notes(&mut child.node);
            }
        }
        None => {}
    }
}

fn shuffled_option_layouts(question: &QuestionNode) -> Vec<OptionLayout> {
    let mut rng = rand::rng();
    let mut layouts = Vec::new();
    for node in question.nodes() {
        let Some(options) = node
            .atomic()
            .and_then(|atomic| atomic.response.options())
            .filter(|options| options.len() > 1)
        else {
            continue;
        };
        let mut placements: Vec<_> = options
            .iter()
            .map(|option| OptionPlacement {
                option_id: option.id,
                label: None,
            })
            .collect();
        // Leave out the original order so enabling shuffle always changes the display.
        loop {
            placements.shuffle(&mut rng);
            if placements
                .iter()
                .map(|option| option.option_id)
                .ne(options.iter().map(|option| option.id))
            {
                break;
            }
        }
        layouts.push(OptionLayout {
            question_node_id: node.id,
            options: placements,
        });
    }
    layouts
}

pub(crate) async fn questions(
    db: &mut PgConnection,
    actor: Actor,
    items: &[SelfTestItem],
) -> Result<HashMap<Uuid, QuestionNode>> {
    questions_for(
        db,
        actor,
        items.iter().map(|item| item.question_revision_id).collect(),
    )
    .await
}

pub(crate) async fn questions_for(
    db: &mut PgConnection,
    actor: Actor,
    ids: Vec<Uuid>,
) -> Result<HashMap<Uuid, QuestionNode>> {
    let mut questions = versions::required_questions(db, actor, ids).await?;
    for question in questions.values_mut() {
        remove_notes(question);
    }
    Ok(questions)
}

pub(crate) fn detail(
    test: &SelfTest,
    items: &[SelfTestItem],
    questions: &HashMap<Uuid, QuestionNode>,
) -> Value {
    let mut value = json!(test);
    value["body"] = json!(test.body);
    value["items"] = json!(items);
    value["questions"] = json!(questions);
    value
}

#[derive(Serialize, ToSchema)]
pub(crate) struct ScoreSummary {
    #[schema(required = true)]
    earned: Option<f64>,
    #[schema(required = true)]
    total: Option<f64>,
    /// Percentage on a 0–100 scale; null when the maximum score is zero.
    #[schema(required = true)]
    rate: Option<f64>,
}

fn weighted_score(
    node: &QuestionNode,
    max: Option<Decimal>,
    limits: &HashMap<Uuid, Decimal>,
    percent: &impl Fn(Uuid) -> Option<u8>,
) -> Option<(Decimal, Decimal)> {
    match &node.content {
        Some(QuestionContent::Atomic(_)) => {
            let max = max?;
            let rate = Decimal::from(percent(node.id)?) / Decimal::ONE_HUNDRED;
            Some((max.checked_mul(rate)?, max))
        }
        Some(QuestionContent::Composite(composite)) => {
            let (earned, total) = composite.subquestions.iter().try_fold(
                (Decimal::ZERO, Decimal::ZERO),
                |(earned, total), child| {
                    let (points, limit) = weighted_score(
                        &child.node,
                        limits.get(&child.node.id).copied(),
                        limits,
                        percent,
                    )?;
                    Some((earned.checked_add(points)?, total.checked_add(limit)?))
                },
            )?;
            max.is_none_or(|max| max == total)
                .then_some((earned, total))
        }
        None if max == Some(Decimal::ZERO) => Some((Decimal::ZERO, Decimal::ZERO)),
        None => None,
    }
}

fn score_summary(
    grades: &[GradeResult],
    items: &[SelfTestItem],
    questions: &HashMap<Uuid, QuestionNode>,
) -> Option<ScoreSummary> {
    if grades.is_empty() || items.is_empty() {
        return None;
    }
    let scores: HashMap<_, _> = grades
        .iter()
        .map(|grade| Some(((grade.item_id, grade.question_node_id), grade.score?)))
        .collect::<Option<_>>()?;
    // Do not show a result if an underlying question is no longer visible.
    if items
        .iter()
        .any(|item| !questions.contains_key(&item.question_revision_id))
    {
        return None;
    }
    let weighted =
        items
            .iter()
            .try_fold((Decimal::ZERO, Decimal::ZERO), |(earned, total), item| {
                let limits = item
                    .node_scores
                    .0
                    .iter()
                    .map(|score| (score.question_node_id, score.score))
                    .collect();
                let root = &questions[&item.question_revision_id];
                let max = item.score.as_deref().and_then(|score| score.parse().ok());
                let (points, limit) = weighted_score(root, max, &limits, &|id| {
                    scores.get(&(item.id, id)).copied()
                })?;
                Some((earned.checked_add(points)?, total.checked_add(limit)?))
            });
    if let Some((earned, total)) = weighted {
        let earned = earned.to_f64()?;
        let total = total.to_f64()?;
        return Some(ScoreSummary {
            earned: Some(earned),
            total: Some(total),
            rate: (total > 0.0).then(|| earned / total * 100.0),
        });
    }
    Some(ScoreSummary {
        earned: None,
        total: None,
        rate: Some(
            scores.values().map(|&score| f64::from(score)).sum::<f64>() / scores.len() as f64,
        ),
    })
}

fn scored_detail(
    test: &SelfTest,
    items: &[SelfTestItem],
    questions: &HashMap<Uuid, QuestionNode>,
) -> Value {
    let mut value = detail(test, items, questions);
    value["score_summary"] = json!(score_summary(&test.grades.0, items, questions));
    value
}

#[derive(Deserialize, Serialize)]
struct ListedSelfTest {
    id: Uuid,
    name: String,
    course_id: Uuid,
    created_at: DateTime<Utc>,
    submitted_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing)]
    grades: Vec<GradeResult>,
    #[serde(skip_deserializing)]
    score_summary: Option<ScoreSummary>,
}

#[derive(sqlx::FromRow)]
struct ListedItem {
    self_test_id: Uuid,
    #[sqlx(flatten)]
    item: SelfTestItem,
}

pub(crate) struct CreatedSelfTest {
    test: SelfTest,
    items: Vec<SelfTestItem>,
    questions: HashMap<Uuid, QuestionNode>,
}

impl CreatedSelfTest {
    pub(crate) fn id(&self) -> Uuid {
        self.test.id
    }
}

pub async fn list(State(app): State<App>, actor: Actor, Query(filters): Query<Filters>) -> Reply {
    let user = actor.require()?;
    courses::validate_periods(filters.periods.as_deref())?;
    let limit = filters.limit.unwrap_or(30).clamp(1, 100);
    let offset = filters.offset.unwrap_or_default().max(0);
    let mut db = app.pool()?.begin().await?;
    sqlx::query("set transaction isolation level repeatable read read only")
        .execute(&mut *db)
        .await?;
    let (DbJson(mut items), total_count): (DbJson<Vec<ListedSelfTest>>, i64) = sqlx::query_as(
        "with matches as (
             select s.id, s.name, s.course_id, s.created_at, s.submitted_at
             from archive.self_tests s
             join archive.courses c on c.id=s.course_id
             join archive.departments d on d.id=c.department_id
             where s.created_by=$1
               and strpos(lower(s.name), lower($2)) > 0
               and ($3::uuid is null or d.institution_id=$3)
               and ($4::uuid is null or c.department_id=$4)
               and ($5::uuid is null or exists (
                   select 1 from archive.courses base where base.id=$5
                   and c.department_id=base.department_id
                   and (c.name=base.name or c.code=base.code)))
               and ($6::text is null or (c.year::text || '-' || c.term) = any(string_to_array($6, ',')))
               and ($7::boolean is null or (s.submitted_at is not null)=$7)
         ), page as (
             select * from matches order by created_at desc, id desc limit $8 offset $9
         ), summaries as (
             select page.*, s.grades from page join archive.self_tests s on s.id=page.id
         )
         select coalesce(jsonb_agg(to_jsonb(summaries) order by created_at desc, id desc), '[]'),
                (select count(*) from matches)
         from summaries",
    )
    .bind(user)
    .bind(filters.q.unwrap_or_default().trim())
    .bind(filters.institution_id)
    .bind(filters.department_id)
    .bind(filters.course_id)
    .bind(filters.periods)
    .bind(filters.submitted)
    .bind(limit)
    .bind(offset)
    .fetch_one(&mut *db)
    .await?;
    let complete: Vec<_> = items
        .iter_mut()
        .filter(|test| {
            !test.grades.is_empty() && test.grades.iter().all(|grade| grade.score.is_some())
        })
        .collect();
    if !complete.is_empty() {
        let ids: Vec<_> = complete.iter().map(|test| test.id).collect();
        let test_items: Vec<ListedItem> = sqlx::query_as(
            "select self_test_id, id, number, question_revision_id, score::text as score, node_scores, option_layouts
             from archive.self_test_items where self_test_id = any($1) order by self_test_id, position",
        )
        .bind(ids)
        .fetch_all(&mut *db)
        .await?;
        let revision_ids: Vec<_> = test_items
            .iter()
            .map(|entry| entry.item.question_revision_id)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let questions = versions::visible_question_contents(&mut db, actor, &revision_ids)
            .await?
            .into_iter()
            .map(|(id, content)| Ok((id, records::parse(content)?)))
            .collect::<Result<HashMap<_, _>>>()?;
        let mut by_test: HashMap<_, Vec<_>> = HashMap::new();
        for entry in test_items {
            by_test
                .entry(entry.self_test_id)
                .or_default()
                .push(entry.item);
        }
        for test in complete {
            if let Some(items) = by_test.get(&test.id) {
                test.score_summary = score_summary(&test.grades, items, &questions);
            }
        }
    }
    db.commit().await?;
    let end = offset.saturating_add(limit);
    let next_offset = (end < total_count).then_some(end);
    Ok(Json(
        json!({"items":items,"next_offset":next_offset,"total_count":total_count}),
    ))
}

pub async fn create(
    State(app): State<App>,
    actor: Actor,
    Json(input): Json<SelfTestInput>,
) -> Result<(StatusCode, Json<Value>)> {
    let mut tx = begin_write(&app, actor).await?;
    let created = create_in(&mut tx, actor, input, HashMap::new()).await?;
    tx.commit().await?;
    let response = scored_detail(&created.test, &created.items, &created.questions);
    Ok((StatusCode::CREATED, Json(response)))
}

pub(crate) async fn create_in(
    db: &mut PgConnection,
    actor: Actor,
    input: SelfTestInput,
    mut source_layouts: HashMap<Uuid, Vec<OptionLayout>>,
) -> Result<CreatedSelfTest> {
    let user = actor.require()?;
    require(!input.name.trim().is_empty(), "Self-test name is required")?;
    require(!input.items.is_empty(), "Select at least one question")?;
    courses::read(db, input.course_id).await?;
    let id = Uuid::new_v4();
    let mut body = input.body;
    let mut references = Vec::new();
    if let Some(markdown) = &body {
        references = paper_item_references(markdown);
        require(
            references.len() == input.items.len()
                && unique(references.iter().map(|(_, id)| *id))
                && references
                    .iter()
                    .zip(&input.items)
                    .all(|((_, id), item)| item.id == Some(*id)),
            "Self-test body must reference every item exactly once in item order",
        )?;
    }
    let mut items: Vec<_> = input
        .items
        .into_iter()
        .map(|item| {
            Ok(SelfTestItem {
                id: Uuid::new_v4(),
                number: item.number,
                question_revision_id: item.question_revision_id,
                node_scores: DbJson(item.node_scores),
                option_layouts: DbJson(
                    item.id
                        .and_then(|id| source_layouts.remove(&id))
                        .unwrap_or_default(),
                ),
                score: item
                    .score
                    .map(|score| {
                        let value = score
                            .parse::<rust_decimal::Decimal>()
                            .map_err(|_| "Invalid question points")?;
                        require(
                            value >= rust_decimal::Decimal::ZERO,
                            "Question points cannot be negative",
                        )?;
                        Ok::<_, ApiError>(value.to_string())
                    })
                    .transpose()?,
            })
        })
        .collect::<Result<_>>()?;
    if let Some(markdown) = &mut body {
        for ((range, _), item) in references.into_iter().zip(&items).rev() {
            markdown.replace_range(range, &item.id.to_string());
        }
    }
    let body = body.unwrap_or_else(|| {
        items
            .iter()
            .map(|item| format!("::question{{item=\"{}\"}}", item.id))
            .collect::<Vec<_>>()
            .join("\n\n")
    });
    let questions = questions(db, actor, &items).await?;
    for item in &mut items {
        let question = &questions[&item.question_revision_id];
        NodeScore::validate_all(&item.node_scores.0, question)?;
        if input.shuffle_options {
            item.option_layouts = DbJson(shuffled_option_layouts(question));
        } else {
            OptionLayout::validate_all(&item.option_layouts.0, question)?;
        }
    }
    for question in questions.values() {
        require(
            question.nodes().iter().any(|node| node.atomic().is_some()),
            "Question has no answerable node",
        )?;
    }
    let test = sqlx::query_as(
        "insert into archive.self_tests (id,created_by,name,body,course_id) values ($1,$2,$3,$4,$5) returning *",
    )
    .bind(id)
    .bind(user)
    .bind(input.name.trim())
    .bind(body)
    .bind(input.course_id)
    .fetch_one(&mut *db)
    .await?;
    let item_ids: Vec<_> = items.iter().map(|item| item.id).collect();
    let revision_ids: Vec<_> = items.iter().map(|item| item.question_revision_id).collect();
    let numbers: Vec<_> = items.iter().map(|item| item.number.as_deref()).collect();
    let scores: Vec<_> = items.iter().map(|item| item.score.as_deref()).collect();
    let node_scores: Vec<_> = items.iter().map(|item| &item.node_scores).collect();
    let option_layouts: Vec<_> = items.iter().map(|item| &item.option_layouts).collect();
    sqlx::query(
        "insert into archive.self_test_items (self_test_id,id,question_revision_id,number,score,position,node_scores,option_layouts)
         select $1,id,revision,number,score::numeric,ordinal-1,node_scores,option_layouts
           from unnest($2::uuid[],$3::uuid[],$4::text[],$5::text[],$6::jsonb[],$7::jsonb[])
           with ordinality as item(id,revision,number,score,node_scores,option_layouts,ordinal)",
    )
    .bind(id)
    .bind(item_ids)
    .bind(revision_ids)
    .bind(numbers)
    .bind(scores)
    .bind(node_scores)
    .bind(option_layouts)
    .execute(db)
    .await?;
    Ok(CreatedSelfTest {
        test,
        items,
        questions,
    })
}

pub async fn read(State(app): State<App>, actor: Actor, Path(id): Path<Uuid>) -> Reply {
    let user = actor.require()?;
    let mut db = app.pool()?.begin().await?;
    sqlx::query("set transaction isolation level repeatable read read only")
        .execute(&mut *db)
        .await?;
    let test = load(&mut db, user, id, false).await?;
    let items = items(&mut db, id).await?;
    let questions = questions(&mut db, actor, &items).await?;
    Ok(Json(scored_detail(&test, &items, &questions)))
}

fn valid_answer(question: &AtomicQuestion, answer: &ResponseValue) -> bool {
    match (&question.response, answer) {
        (ResponseType::TrueFalse {}, ResponseValue::TrueFalse(_)) => true,
        (ResponseType::SingleChoice { options }, ResponseValue::Text(option)) => option
            .parse::<Uuid>()
            .is_ok_and(|id| options.iter().any(|entry| entry.id == id)),
        (ResponseType::MultipleChoice { options }, ResponseValue::Options(selected)) => {
            selected.iter().collect::<BTreeSet<_>>().len() == selected.len()
                && selected
                    .iter()
                    .all(|id| options.iter().any(|entry| entry.id == *id))
        }
        (ResponseType::FillBlank, ResponseValue::Blanks(blanks)) => {
            let count = blank_count(question.stem.as_deref().unwrap_or_default());
            blanks.keys().all(|key| {
                key.parse::<usize>()
                    .is_ok_and(|index| (1..=count).contains(&index) && key == &index.to_string())
            })
        }
        (ResponseType::Subjective, ResponseValue::Text(_)) => true,
        _ => false,
    }
}

pub async fn save_answer(
    State(app): State<App>,
    actor: Actor,
    Path(id): Path<Uuid>,
    Json(input): Json<ResponseAnswer>,
) -> Reply {
    let user = actor.require()?;
    let mut tx = begin_write(&app, actor).await?;
    let mut test = load(&mut tx, user, id, true).await?;
    if test.submitted_at.is_some() {
        return Err(SUBMITTED);
    }
    let revision_id = sqlx::query_scalar(
        "select question_revision_id from archive.self_test_items where self_test_id=$1 and id=$2",
    )
    .bind(id)
    .bind(input.item_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or("Invalid answer target")?;
    let (_, question) = versions::question(&mut tx, actor, revision_id).await?;
    let node = question
        .nodes()
        .into_iter()
        .find(|node| node.id == input.question_node_id)
        .and_then(QuestionNode::atomic)
        .ok_or("Invalid answer target")?;
    let response = json!(input);
    apply_answer(&mut test, node, input)?;
    store_work(&mut tx, &test).await?;
    tx.commit().await?;
    Ok(Json(response))
}

pub(crate) fn apply_answer(
    test: &mut SelfTest,
    node: &AtomicQuestion,
    mut input: ResponseAnswer,
) -> Result<()> {
    require(
        input
            .answer
            .as_ref()
            .is_none_or(|answer| valid_answer(node, answer)),
        "Answer does not match the question",
    )?;
    test.answers.0.retain(|entry| {
        (entry.item_id, entry.question_node_id) != (input.item_id, input.question_node_id)
    });
    if let Some(ResponseValue::Blanks(blanks)) = &mut input.answer {
        blanks.retain(|_, value| !value.trim().is_empty());
    }
    if input.answer.as_ref().is_some_and(has_response) {
        test.answers.0.push(input);
    }
    Ok(())
}

pub(crate) async fn store_work(db: &mut PgConnection, test: &SelfTest) -> Result<()> {
    sqlx::query("update archive.self_tests set answers=$2,marked_item_ids=$3 where id=$1")
        .bind(test.id)
        .bind(&test.answers)
        .bind(&test.marked_item_ids)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn save_mark(
    State(app): State<App>,
    actor: Actor,
    Path(id): Path<Uuid>,
    Json(input): Json<SelfTestItemMark>,
) -> Reply {
    let user = actor.require()?;
    let mut tx = begin_write(&app, actor).await?;
    // Lock the same parent row as submission so marks freeze with the answers.
    let submitted_at: Option<DateTime<Utc>> = sqlx::query_scalar(
        "select submitted_at from archive.self_tests where created_by=$1 and id=$2 for update",
    )
    .bind(user)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(NOT_FOUND)?;
    if submitted_at.is_some() {
        return Err(SUBMITTED);
    }
    let updated = sqlx::query(
        "update archive.self_tests
         set marked_item_ids = case
             when not $3 then array_remove(marked_item_ids, $2)
             when $2 = any(marked_item_ids) then marked_item_ids
             else array_append(marked_item_ids, $2)
         end
         where id=$1 and exists (
             select 1 from archive.self_test_items where self_test_id=$1 and id=$2
         )",
    )
    .bind(id)
    .bind(input.item_id)
    .bind(input.marked)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() == 0 {
        return Err(NOT_FOUND);
    }
    tx.commit().await?;
    Ok(Json(json!(input)))
}

struct Reference {
    id: Uuid,
    answer: Option<Answer>,
}

#[derive(PartialEq, Eq)]
enum AnswerKey {
    Single(Uuid),
    TrueFalse(bool),
    Multiple(BTreeSet<Uuid>),
    Blanks(Vec<BTreeSet<String>>),
}

fn answer_key(answer: &Answer, question: &AtomicQuestion) -> Option<AnswerKey> {
    match answer {
        Answer::TrueFalse { correct } => Some(AnswerKey::TrueFalse(*correct)),
        Answer::SingleChoice { correct_option_id } => Some(AnswerKey::Single(*correct_option_id)),
        Answer::MultipleChoice { correct_option_ids } => Some(AnswerKey::Multiple(
            correct_option_ids.iter().copied().collect(),
        )),
        Answer::FillBlank { blanks } => {
            let count = blank_count(question.stem.as_deref().unwrap_or_default());
            let mut keys = vec![BTreeSet::new(); count];
            for blank in blanks {
                let accepted = keys.get_mut(blank.index.checked_sub(1)?)?;
                accepted.extend(blank.accepted_answers.iter().cloned());
            }
            (count > 0 && keys.iter().all(|key| !key.is_empty())).then_some(AnswerKey::Blanks(keys))
        }
        Answer::Subjective { .. } => None,
    }
}

fn has_response(answer: &ResponseValue) -> bool {
    match answer {
        ResponseValue::Text(text) => !text.trim().is_empty(),
        ResponseValue::Options(options) => !options.is_empty(),
        ResponseValue::Blanks(blanks) => blanks.values().any(|value| !value.trim().is_empty()),
        ResponseValue::TrueFalse(_) => true,
    }
}

fn auto_score(
    question: &AtomicQuestion,
    answer: Option<&ResponseValue>,
    references: &[Reference],
) -> std::result::Result<u8, PendingReason> {
    use PendingReason::*;
    let Some(answer) = answer.filter(|answer| has_response(answer)) else {
        return Ok(0);
    };
    if matches!(question.response, ResponseType::Subjective) {
        return Err(Subjective);
    }
    let mut keys = references
        .iter()
        .filter_map(|reference| reference.answer.as_ref())
        .map(|answer| answer_key(answer, question).ok_or(MissingReference));
    let key = keys.next().ok_or(MissingReference)??;
    for other in keys {
        if other? != key {
            return Err(ConflictingReferences);
        }
    }
    match (key, answer) {
        (AnswerKey::TrueFalse(correct), ResponseValue::TrueFalse(selected)) => {
            Ok(100 * u8::from(*selected == correct))
        }
        (AnswerKey::Single(correct), ResponseValue::Text(selected)) => {
            Ok(100 * u8::from(selected.parse::<Uuid>() == Ok(correct)))
        }
        (AnswerKey::Multiple(correct), ResponseValue::Options(selected)) => {
            Ok(100 * u8::from(selected.iter().copied().collect::<BTreeSet<_>>() == correct))
        }
        (AnswerKey::Blanks(expected), ResponseValue::Blanks(blanks)) => {
            let mut correct = 0;
            for (index, accepted) in expected.iter().enumerate() {
                if blanks
                    .get(&(index + 1).to_string())
                    .is_some_and(|text| accepted.contains(text))
                {
                    correct += 1;
                }
            }
            Ok(((100 * correct + expected.len() / 2) / expected.len()) as u8)
        }
        _ => Err(NotComparable),
    }
}

async fn references(
    db: &mut PgConnection,
    actor: Actor,
    questions: &HashMap<Uuid, QuestionNode>,
) -> Result<HashMap<(Uuid, Uuid), Vec<Reference>>> {
    let ids: Vec<_> = questions.keys().copied().collect();
    let mut references = HashMap::<_, Vec<_>>::new();
    for solution in versions::question_solutions(db, actor, &ids).await? {
        let question_id: Uuid = records::parse(solution["question_revision_id"].clone())?;
        let node_id: Uuid = records::parse(solution["question_node_id"].clone())?;
        let revision = &solution["current_revision"];
        references
            .entry((question_id, node_id))
            .or_default()
            .push(Reference {
                id: records::parse(revision["id"].clone())?,
                answer: records::parse(revision["answer"].clone())?,
            });
    }
    Ok(references)
}

pub async fn submit(
    State(app): State<App>,
    actor: Actor,
    Path(id): Path<Uuid>,
    body: Bytes,
) -> Reply {
    let user = actor.require()?;
    require(body.is_empty(), "Submission has no request body")?;
    let mut tx = begin_write(&app, actor).await?;
    let mut test = load(&mut tx, user, id, true).await?;
    submit_in(&mut tx, actor, &mut test).await?;
    tx.commit().await?;
    Ok(Json(json!(test)))
}

pub(crate) async fn submit_in(
    db: &mut PgConnection,
    actor: Actor,
    test: &mut SelfTest,
) -> Result<()> {
    if test.submitted_at.is_none() {
        let items = items(db, test.id).await?;
        let questions = questions(db, actor, &items).await?;
        let references = references(db, actor, &questions).await?;
        let answers: HashMap<_, _> = test
            .answers
            .0
            .iter()
            .map(|entry| {
                (
                    (entry.item_id, entry.question_node_id),
                    entry.answer.as_ref(),
                )
            })
            .collect();
        for item in &items {
            for node in questions[&item.question_revision_id].nodes() {
                let Some(question) = node.atomic() else {
                    continue;
                };
                let references = references
                    .get(&(item.question_revision_id, node.id))
                    .map_or(&[][..], Vec::as_slice);
                let answer = answers.get(&(item.id, node.id)).copied().flatten();
                let (status, score, pending_reason) = match auto_score(question, answer, references)
                {
                    Ok(score) => (GradeStatus::AutoGraded, Some(score), None),
                    Err(reason) => (GradeStatus::Pending, None, Some(reason)),
                };
                test.grades.0.push(GradeResult {
                    item_id: item.id,
                    question_node_id: node.id,
                    status,
                    pending_reason,
                    score,
                    feedback: None,
                    reference_revision_ids: references
                        .iter()
                        .map(|reference| reference.id)
                        .collect(),
                });
            }
        }
        test.submitted_at = sqlx::query_scalar(
            "update archive.self_tests set submitted_at=clock_timestamp(),grades=$2 where id=$1 returning submitted_at",
        ).bind(test.id).bind(&test.grades).fetch_one(db).await?;
    }
    Ok(())
}

pub async fn grading(State(app): State<App>, actor: Actor, Path(id): Path<Uuid>) -> Reply {
    let user = actor.require()?;
    let mut db = app.pool()?.begin().await?;
    sqlx::query("set transaction isolation level repeatable read read only")
        .execute(&mut *db)
        .await?;
    let test = load(&mut db, user, id, false).await?;
    if test.submitted_at.is_none() {
        return Err(NOT_SUBMITTED);
    }
    let items = items(&mut db, id).await?;
    let questions = questions(&mut db, actor, &items).await?;
    let ids = test
        .grades
        .0
        .iter()
        .flat_map(|grade| grade.reference_revision_ids.iter().copied());
    let solutions = grading_references(&mut db, actor, ids).await?;
    let mut value = scored_detail(&test, &items, &questions);
    value["solutions"] = json!(solutions);
    Ok(Json(value))
}

pub(crate) async fn grading_references(
    db: &mut PgConnection,
    actor: Actor,
    ids: impl IntoIterator<Item = Uuid>,
) -> Result<HashMap<Uuid, SolutionContent>> {
    versions::visible_revisions(db, actor, ids.into_iter().map(|id| (id, true)).collect())
        .await?
        .into_iter()
        .map(|((id, _), revision)| Ok((id, records::parse(revision.content)?)))
        .collect()
}

pub async fn save_grade(
    State(app): State<App>,
    actor: Actor,
    Path(id): Path<Uuid>,
    Json(input): Json<GradeInput>,
) -> Reply {
    let user = actor.require()?;
    let mut tx = begin_write(&app, actor).await?;
    let mut test = load(&mut tx, user, id, true).await?;
    if test.submitted_at.is_none() {
        return Err(NOT_SUBMITTED);
    }
    let fill_blank = if input
        .feedback
        .as_ref()
        .is_none_or(|text| text.trim().is_empty())
    {
        let item = items(&mut tx, id)
            .await?
            .into_iter()
            .find(|item| item.id == input.item_id)
            .ok_or("Invalid grading target")?;
        let (_, question) = versions::question(&mut tx, actor, item.question_revision_id).await?;
        let node = question
            .nodes()
            .into_iter()
            .find(|node| node.id == input.question_node_id)
            .and_then(QuestionNode::atomic)
            .ok_or("Invalid grading target")?;
        matches!(node.response, ResponseType::FillBlank)
    } else {
        false
    };
    let response = json!(apply_grade(&mut test, input, fill_blank)?);
    store_grades(&mut tx, &test).await?;
    tx.commit().await?;
    Ok(Json(response))
}

pub(crate) fn apply_grade(
    test: &mut SelfTest,
    input: GradeInput,
    fill_blank: bool,
) -> Result<&GradeResult> {
    require(
        input.score <= 100,
        "Score must be an integer between 0 and 100",
    )?;
    let feedback = input.feedback.filter(|text| !text.trim().is_empty());
    require(feedback.is_some() || fill_blank, "Feedback is required")?;
    if test.submitted_at.is_none() {
        return Err(NOT_SUBMITTED);
    }
    let grade = test
        .grades
        .0
        .iter_mut()
        .find(|grade| {
            (grade.item_id, grade.question_node_id) == (input.item_id, input.question_node_id)
        })
        .ok_or("Invalid grading target")?;
    if grade.status != GradeStatus::Pending {
        if grade.status == GradeStatus::AgentGraded
            && grade.score == Some(input.score)
            && grade.feedback == feedback
        {
            return Ok(grade);
        }
        return Err(ApiError(
            StatusCode::CONFLICT,
            "This question has already been graded",
        ));
    }
    grade.status = GradeStatus::AgentGraded;
    grade.pending_reason = None;
    grade.score = Some(input.score);
    grade.feedback = feedback;
    Ok(grade)
}

pub(crate) async fn store_grades(db: &mut PgConnection, test: &SelfTest) -> Result<()> {
    sqlx::query("update archive.self_tests set grades=$2 where id=$1")
        .bind(test.id)
        .bind(&test.grades)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn delete(
    State(app): State<App>,
    actor: Actor,
    Path(id): Path<Uuid>,
) -> Result<StatusCode> {
    delete_owned(&app, actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn delete_owned(app: &App, actor: Actor, id: Uuid) -> Result<()> {
    let user = actor.require()?;
    let mut tx = begin_write(app, actor).await?;
    let result = sqlx::query("delete from archive.self_tests where created_by=$1 and id=$2")
        .bind(user)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    if result.rows_affected() == 0 {
        return Err(NOT_FOUND);
    }
    tx.commit().await?;
    Ok(())
}
