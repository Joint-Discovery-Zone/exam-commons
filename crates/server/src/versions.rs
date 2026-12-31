use super::*;
use axum::extract::{Path, State};
use chrono::{DateTime, Utc};
use exam_commons_domain::*;
use records::{Record, all_visible, dependencies, enum_text, parse, record, versioned, visible};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use std::collections::{HashMap, HashSet};
use utoipa::ToSchema;

#[derive(Serialize, ToSchema)]
#[serde(tag = "kind", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Appearance {
    Paper {
        paper_id: Uuid,
        paper_revision_id: Uuid,
        paper_version: i32,
        course_id: Uuid,
        name: String,
        item_id: Uuid,
        position: usize,
        number: Option<String>,
        question_revision_id: Uuid,
    },
    Assignment {
        assignment_id: Uuid,
        name: String,
        item_id: Uuid,
        position: i32,
        number: Option<String>,
        question_revision_id: Uuid,
    },
}

#[derive(Clone, sqlx::FromRow)]
pub struct Revision {
    pub id: Uuid,
    pub object_id: Uuid,
    pub version: i32,
    pub content: Value,
    pub course_id: Option<Uuid>,
    pub change_summary: Option<String>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub kind: String,
}

impl Revision {
    pub async fn response(&self, db: &mut PgConnection, actor: Actor) -> Result<Value> {
        let ids = if self.kind == "questions" {
            vec![]
        } else {
            self.sources(db, actor)
                .await?
                .into_iter()
                .map(|row| row.id)
                .collect()
        };
        Ok(self.projection(ids))
    }

    fn projection(&self, source_ids: Vec<Uuid>) -> Value {
        let kind = self.kind.as_str();
        let mut value = if kind == "questions" {
            json!({"content":self.content})
        } else {
            self.snapshot()
        };
        let owner_key = match kind {
            "papers" => "paper_id",
            "solutions" => "solution_id",
            _ => "question_id",
        };
        value[owner_key] = json!(self.object_id);
        value["id"] = json!(self.id);
        value["version"] = json!(self.version);
        value["change_summary"] = json!(self.change_summary);
        value["created_by"] = json!(self.created_by);
        value["created_at"] = json!(self.created_at);
        if kind != "questions" {
            value["source_ids"] = json!(source_ids);
        }
        value
    }

    pub(crate) async fn sources(&self, db: &mut PgConnection, actor: Actor) -> Result<Vec<Record>> {
        sqlx::query_as(concat!(
            "select o.* from archive.revision_sources s
             join archive.objects o on o.id=s.source_id where s.revision_id=$4 and ",
            records::visible_predicate!(),
            " and ",
            records::dependencies_visible!("select o.id,null::uuid"),
            " order by s.position",
        ))
        .bind(actor.id)
        .bind(actor.admin)
        .bind(actor.reviewer)
        .bind(self.id)
        .fetch_all(db)
        .await
        .map_err(Into::into)
    }

    pub(crate) fn snapshot(&self) -> Value {
        if self.kind == "papers" {
            paper_snapshot(self.content.clone(), self.course_id)
        } else {
            self.content.clone()
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(tag = "code", rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum SolutionWarning {
    /// The listed blanks contain markup-like characters that are treated literally.
    LiteralBlankAnswer { blank_indexes: Vec<usize> },
    /// Visible answers for the same question node disagree with this answer.
    ConflictingReference { revision_ids: Vec<Uuid> },
}

async fn solution_warnings(
    db: &mut PgConnection,
    actor: Actor,
    row: &Record,
    revision: &Revision,
    previous: Option<Uuid>,
) -> Result<Vec<SolutionWarning>> {
    let answer: Option<Answer> = parse(revision.content["answer"].clone())?;
    let conflicts = match &answer {
        Some(Answer::FillBlank { blanks }) => {
            let blank_indexes: Vec<_> = blanks
                .iter()
                .filter(|blank| {
                    blank.accepted_answers.iter().any(|text| {
                        text.contains([
                            '$', '\\', '`', '*', '_', '^', '~', '#', '[', ']', '<', '>', '{', '}',
                            '|',
                        ])
                    })
                })
                .map(|blank| blank.index)
                .collect();
            return Ok(if blank_indexes.is_empty() {
                vec![]
            } else {
                vec![SolutionWarning::LiteralBlankAnswer { blank_indexes }]
            });
        }
        Some(
            Answer::SingleChoice { .. } | Answer::MultipleChoice { .. } | Answer::TrueFalse { .. },
        ) => |other: &Answer| match (answer.as_ref(), other) {
            (
                Some(Answer::SingleChoice {
                    correct_option_id: a,
                }),
                Answer::SingleChoice {
                    correct_option_id: b,
                },
            ) => a != b,
            (Some(Answer::TrueFalse { correct: a }), Answer::TrueFalse { correct: b }) => a != b,
            (
                Some(Answer::MultipleChoice {
                    correct_option_ids: a,
                }),
                Answer::MultipleChoice {
                    correct_option_ids: b,
                },
            ) => a.iter().collect::<HashSet<_>>() != b.iter().collect(),
            _ => false,
        },
        _ => return Ok(vec![]),
    };

    let question_id = parse(row.data["question_revision_id"].clone())?;
    let mut revision_ids = Vec::new();
    for reference in question_solutions(db, actor, &[question_id]).await? {
        if reference["id"] == json!(row.id)
            || reference["question_node_id"] != row.data["question_node_id"]
        {
            continue;
        }
        let current = &reference["current_revision"];
        if parse::<Option<Answer>>(current["answer"].clone())?
            .is_some_and(|other| conflicts(&other))
        {
            revision_ids.push(parse(current["id"].clone())?);
        }
    }
    if let Some(id) = previous {
        let current = load(db, id).await?;
        if parse::<Option<Answer>>(current.content["answer"].clone())?
            .is_some_and(|other| conflicts(&other))
        {
            revision_ids.push(id);
        }
    }
    Ok(if revision_ids.is_empty() {
        vec![]
    } else {
        vec![SolutionWarning::ConflictingReference { revision_ids }]
    })
}

pub(crate) fn paper_snapshot(mut content: Value, course_id: Option<Uuid>) -> Value {
    if let Some(fields) = content.as_object_mut() {
        fields.insert("course_id".into(), json!(course_id));
    }
    content
}

macro_rules! select_revision {
    ($clause:literal) => { concat!("select r.*, o.kind from archive.revisions r join archive.objects o on o.id=r.object_id ", $clause) };
}

pub async fn load(db: &mut PgConnection, id: Uuid) -> Result<Revision> {
    sqlx::query_as(select_revision!("where r.id=$1"))
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(NOT_FOUND)
}

pub async fn accessible(db: &mut PgConnection, actor: Actor, id: Uuid) -> Result<Revision> {
    let revision = load(db, id).await?;
    if !visible(db, actor, revision.object_id, Some(id)).await? {
        return Err(NOT_FOUND);
    }
    Ok(revision)
}

pub async fn question(
    db: &mut PgConnection,
    actor: Actor,
    id: Uuid,
) -> Result<(Revision, QuestionNode)> {
    let revision = accessible(db, actor, id).await?;
    require(revision.kind == "questions", "Expected a question revision")?;
    let content = parse(revision.content.clone())?;
    Ok((revision, content))
}

pub(crate) async fn required_questions(
    db: &mut PgConnection,
    actor: Actor,
    ids: impl IntoIterator<Item = Uuid>,
) -> Result<HashMap<Uuid, QuestionNode>> {
    Ok(required_question_revisions(db, actor, ids)
        .await?
        .into_iter()
        .map(|(revision, root)| (revision.id, root))
        .collect())
}

async fn required_question_revisions(
    db: &mut PgConnection,
    actor: Actor,
    ids: impl IntoIterator<Item = Uuid>,
) -> Result<Vec<(Revision, QuestionNode)>> {
    let ids: HashSet<_> = ids.into_iter().collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<_> = ids.into_iter().collect();
    let revisions: Vec<Revision> = sqlx::query_as(select_revision!("where r.id = any($1)"))
        .bind(&ids)
        .fetch_all(&mut *db)
        .await?;
    if revisions.len() != ids.len() {
        return Err(NOT_FOUND);
    }
    let object_ids: Vec<_> = revisions.iter().map(|row| row.object_id).collect();
    let revision_ids: Vec<_> = revisions.iter().map(|row| Some(row.id)).collect();
    if !all_visible(db, actor, &object_ids, &revision_ids, true).await? {
        return Err(NOT_FOUND);
    }
    revisions
        .into_iter()
        .map(|row| {
            require(row.kind == "questions", "Expected a question revision")?;
            let root = parse(row.content.clone())?;
            Ok((row, root))
        })
        .collect()
}

pub(crate) const QUESTION_BATCH_LIMIT: usize = 100;

pub async fn question_batch(
    State(app): State<App>,
    actor: Actor,
    Json(ids): Json<Vec<Uuid>>,
) -> Reply {
    require(
        !ids.is_empty() && ids.len() <= QUESTION_BATCH_LIMIT,
        "Expected between 1 and 100 question revision IDs",
    )?;
    let mut db = app.pool()?.acquire().await?;
    Ok(Json(json!(
        visible_question_contents(&mut db, actor, &ids).await?
    )))
}

pub(crate) async fn visible_question_contents(
    db: &mut PgConnection,
    actor: Actor,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, Value>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let sql = concat!(
        "select r.id, r.content from archive.revisions r
         join archive.objects o on o.id = r.object_id
         where o.kind = 'questions' and r.id = any($4) and ",
        records::dependencies_visible!("select r.object_id, r.id"),
    );
    let rows: Vec<(Uuid, Value)> = sqlx::query_as(sql)
        .bind(actor.id)
        .bind(actor.admin)
        .bind(actor.reviewer)
        .bind(ids)
        .fetch_all(db)
        .await?;
    Ok(rows.into_iter().collect())
}

pub async fn revision(State(app): State<App>, actor: Actor, Path(id): Path<Uuid>) -> Reply {
    let mut db = app.pool()?.acquire().await?;
    let row = accessible(&mut db, actor, id).await?;
    Ok(Json(row.response(&mut db, actor).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Create {
    content: Value,
    #[serde(default)]
    source_ids: Vec<Uuid>,
    status: Option<PublicationStatus>,
    change_summary: Option<String>,
    question_revision_id: Option<Uuid>,
    question_node_id: Option<Uuid>,
    #[serde(default)]
    new_questions: Vec<NewQuestion>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct NewQuestion {
    /// Client-generated ID used as question_revision_id in a paper or assignment.
    revision_id: Uuid,
    content: QuestionNode,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Edit {
    base_revision_id: Uuid,
    content: Value,
    source_ids: Option<Vec<Uuid>>,
    change_summary: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Restore {
    base_revision_id: Uuid,
    change_summary: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Publish {
    base_revision_id: Uuid,
    status: PublicationStatus,
}

pub async fn create(
    db: &mut PgConnection,
    actor: Actor,
    kind: &str,
    id: Uuid,
    value: Value,
) -> Result<Value> {
    let mut input: Create = parse(value)?;
    let status = input.status.unwrap_or(PublicationStatus::Draft);
    require(
        status != PublicationStatus::Withdrawn,
        "A new record cannot be withdrawn",
    )?;
    if !input.new_questions.is_empty() {
        require(
            kind == "papers",
            "Import new questions when creating a paper or saving an assignment",
        )?;
        let paper: PaperContent = parse(input.content.clone())?;
        let referenced: HashSet<_> = paper
            .items()
            .filter_map(|item| item.question_revision_id)
            .collect();
        import_questions(
            db,
            actor,
            &referenced,
            std::mem::take(&mut input.new_questions),
            status,
        )
        .await?;
    }
    create_record(db, actor, kind, id, Uuid::new_v4(), input).await
}

pub(crate) async fn import_questions(
    db: &mut PgConnection,
    actor: Actor,
    referenced: &HashSet<Uuid>,
    questions: Vec<NewQuestion>,
    status: PublicationStatus,
) -> Result<()> {
    require(
        unique(questions.iter().map(|question| question.revision_id)),
        "An imported question revision ID cannot be repeated",
    )?;
    for question in questions {
        require(
            referenced.contains(&question.revision_id),
            "Every imported question must be referenced by an item",
        )?;
        create_record(
            db,
            actor,
            "questions",
            Uuid::new_v4(),
            question.revision_id,
            Create {
                content: json!(question.content),
                source_ids: vec![],
                status: Some(status),
                change_summary: None,
                question_revision_id: None,
                question_node_id: None,
                new_questions: vec![],
            },
        )
        .await?;
    }
    Ok(())
}

async fn create_record(
    db: &mut PgConnection,
    actor: Actor,
    kind: &str,
    id: Uuid,
    revision_id: Uuid,
    input: Create,
) -> Result<Value> {
    let data = if kind == "solutions" {
        json!({"question_revision_id": input.question_revision_id.ok_or("Missing question_revision_id")?,
            "question_node_id": input.question_node_id.ok_or("Missing question_node_id")?})
    } else {
        require(
            input.question_revision_id.is_none() && input.question_node_id.is_none(),
            "Unexpected solution target",
        )?;
        json!({})
    };
    let status = enum_text(&input.status.unwrap_or(PublicationStatus::Draft));
    let row: Record = sqlx::query_as(
        "insert into archive.objects (id,kind,current_revision_id,status,data)
        values ($1,$2,$3,$4,$5) returning *",
    )
    .bind(id)
    .bind(kind)
    .bind(revision_id)
    .bind(&status)
    .bind(data)
    .fetch_one(&mut *db)
    .await?;
    check_sources(db, actor, &input.source_ids).await?;
    let revision = append(
        db,
        actor,
        &row,
        revision_id,
        1,
        input.content,
        input.change_summary,
    )
    .await?;
    set_sources(db, revision_id, &input.source_ids).await?;
    let mut result = row.response();
    result["current_revision"] = revision.response(db, actor).await?;
    if kind == "solutions" {
        result["warnings"] = json!(solution_warnings(db, actor, &row, &revision, None).await?);
    }
    Ok(result)
}

pub(crate) async fn check_sources(db: &mut PgConnection, actor: Actor, ids: &[Uuid]) -> Result<()> {
    require(unique(ids), "Duplicate source reference")?;
    for id in ids {
        record(db, actor, "sources", *id).await?;
    }
    Ok(())
}

async fn set_sources(db: &mut PgConnection, revision: Uuid, ids: &[Uuid]) -> Result<()> {
    if !ids.is_empty() {
        sqlx::query(
            "insert into archive.revision_sources (revision_id, source_id, position)
             select $1, source_id, position from unnest($2::uuid[])
             with ordinality as linked(source_id, position)",
        )
        .bind(revision)
        .bind(ids)
        .execute(db)
        .await?;
    }
    Ok(())
}

async fn append(
    db: &mut PgConnection,
    actor: Actor,
    row: &Record,
    id: Uuid,
    version: i32,
    value: Value,
    summary: Option<String>,
) -> Result<Revision> {
    let mut refs = HashSet::new();
    let mut targets = Vec::new();
    // Published revisions must reference data readable by guests. Authorship
    // does not implicitly grant permission to expose a draft dependency.
    let reader = if row.status.as_deref() == Some("PUBLISHED") {
        Actor::default()
    } else {
        actor
    };
    let mut course_id = None;
    let content = match row.kind.as_str() {
        "questions" => {
            let root: QuestionNode = parse(value)?;
            root.validate()?;
            for node in root.nodes() {
                if let Some(atomic) = node.atomic() {
                    refs.extend(atomic.tag_ids.iter().map(|id| (*id, None)));
                }
            }
            for (id, _) in &refs {
                record(db, reader, "tags", *id).await?;
            }
            json!(root)
        }
        "papers" => {
            let mut paper: PaperContent = parse(value)?;
            paper.prepare()?;
            courses::read(db, paper.course_id).await?;
            course_id = Some(paper.course_id);
            let questions: HashMap<_, _> = required_question_revisions(
                db,
                reader,
                paper.items().filter_map(|item| item.question_revision_id),
            )
            .await?
            .into_iter()
            .map(|(revision, root)| {
                refs.insert((revision.object_id, Some(revision.id)));
                (revision.id, root)
            })
            .collect();
            for item in paper.items() {
                targets.push((item.id, "PAPER_ITEM"));
                item.validate(item.question_revision_id.and_then(|id| questions.get(&id)))?;
            }
            let mut content = json!(paper);
            content.as_object_mut().unwrap().remove("course_id");
            content
        }
        "solutions" => {
            let question_id: Uuid = parse(row.data["question_revision_id"].clone())?;
            let node_id: Uuid = parse(row.data["question_node_id"].clone())?;
            let (revision, root) = question(db, reader, question_id).await?;
            refs.insert((revision.object_id, Some(revision.id)));
            let node = root
                .nodes()
                .into_iter()
                .find(|node| node.id == node_id)
                .and_then(QuestionNode::atomic)
                .ok_or("Solution must target an existing atomic question node")?;
            let solution: SolutionContent = parse(value)?;
            solution.validate(node)?;
            json!(solution)
        }
        _ => return Err(NOT_FOUND),
    };
    sqlx::query(
        "insert into archive.revisions (id,object_id,version,content,change_summary,created_by,course_id,object_kind)
        values ($1,$2,$3,$4,$5,$6,$7,$8)",
    )
    .bind(id)
    .bind(row.id)
    .bind(version)
    .bind(content)
    .bind(summary)
    .bind(actor.require()?)
    .bind(course_id)
    .bind(&row.kind)
    .execute(&mut *db)
    .await?;
    dependencies(db, None, Some(id), &refs).await?;
    for (target_id, kind) in targets {
        sqlx::query("insert into archive.targets (id,revision_id,kind) values ($1,$2,$3)")
            .bind(target_id)
            .bind(id)
            .bind(kind)
            .execute(&mut *db)
            .await?;
    }
    load(db, id).await
}

async fn locked(
    db: &mut PgConnection,
    actor: Actor,
    kind: &str,
    id: Uuid,
    base: Uuid,
) -> Result<Record> {
    if !versioned(kind) {
        return Err(NOT_FOUND);
    }
    let row: Record =
        sqlx::query_as("select * from archive.objects where kind=$1 and id=$2 for update")
            .bind(kind)
            .bind(id)
            .fetch_optional(db)
            .await?
            .ok_or(NOT_FOUND)?;
    if row.status.as_deref() == Some("WITHDRAWN") && !actor.admin {
        return Err(NOT_FOUND);
    }
    if row.current_revision_id != Some(base) {
        return Err(CONFLICT);
    }
    Ok(row)
}

async fn update(
    db: &mut PgConnection,
    actor: Actor,
    row: &Record,
    value: Value,
    summary: Option<String>,
    source_ids: Option<Vec<Uuid>>,
    copy_sources_from: Uuid,
) -> Result<Revision> {
    let base = load(db, row.current_revision_id.ok_or(NOT_FOUND)?).await?;
    let id = Uuid::new_v4();
    let revision = append(
        db,
        actor,
        row,
        id,
        base.version
            .checked_add(1)
            .ok_or("Revision number exhausted")?,
        value,
        summary,
    )
    .await?;
    if row.kind != "questions" {
        if let Some(ids) = source_ids {
            check_sources(db, actor, &ids).await?;
            set_sources(db, id, &ids).await?;
        } else {
            sqlx::query(
                "insert into archive.revision_sources (revision_id, source_id, position)
                 select $1, source_id, position from archive.revision_sources where revision_id=$2",
            )
            .bind(id)
            .bind(copy_sources_from)
            .execute(&mut *db)
            .await?;
        }
    }
    sqlx::query("update archive.objects set current_revision_id=$1,updated_at=now() where id=$2")
        .bind(id)
        .bind(row.id)
        .execute(db)
        .await?;
    Ok(revision)
}

pub async fn edit(
    State(app): State<App>,
    actor: Actor,
    Path((kind, id)): Path<(String, Uuid)>,
    Json(input): Json<Value>,
) -> Reply {
    let mut tx = begin_write(&app, actor).await?;
    let response = edit_in(&mut tx, actor, &kind, id, input).await?;
    tx.commit().await?;
    Ok(Json(response))
}

pub(crate) async fn edit_in(
    db: &mut PgConnection,
    actor: Actor,
    kind: &str,
    id: Uuid,
    input: Value,
) -> Result<Value> {
    require(
        kind != "questions" || input.get("source_ids").is_none(),
        "Question revisions do not accept source_ids",
    )?;
    let input: Edit = parse(input)?;
    let row = locked(db, actor, kind, id, input.base_revision_id).await?;
    if !visible(db, actor, row.id, row.current_revision_id).await? {
        return Err(NOT_FOUND);
    }
    let revision = update(
        db,
        actor,
        &row,
        input.content,
        input.change_summary,
        input.source_ids,
        input.base_revision_id,
    )
    .await?;
    let mut response = revision.response(db, actor).await?;
    if kind == "solutions" {
        response["warnings"] = json!(
            solution_warnings(db, actor, &row, &revision, Some(input.base_revision_id)).await?
        );
    }
    Ok(response)
}

pub async fn restore(
    State(app): State<App>,
    actor: Actor,
    Path((kind, id, from)): Path<(String, Uuid, Uuid)>,
    Json(input): Json<Restore>,
) -> Reply {
    let mut tx = begin_write(&app, actor).await?;
    let row = locked(&mut tx, actor, &kind, id, input.base_revision_id).await?;
    let source = accessible(&mut tx, actor, from).await?;
    if source.object_id != id {
        return Err(NOT_FOUND);
    }
    let summary = input
        .change_summary
        .or_else(|| Some(format!("Restore revision {}", source.version)));
    let revision = update(&mut tx, actor, &row, source.snapshot(), summary, None, from).await?;
    let mut response = revision.response(&mut tx, actor).await?;
    if kind == "solutions" {
        response["warnings"] = json!(
            solution_warnings(
                &mut tx,
                actor,
                &row,
                &revision,
                Some(input.base_revision_id)
            )
            .await?
        );
    }
    tx.commit().await?;
    Ok(Json(response))
}

pub async fn publication(
    State(app): State<App>,
    actor: Actor,
    Path((kind, id)): Path<(String, Uuid)>,
    Json(input): Json<Publish>,
) -> Reply {
    let mut tx = begin_write(&app, actor).await?;
    let row = locked(&mut tx, actor, &kind, id, input.base_revision_id).await?;
    let row = set_status(&mut tx, actor, row, input.status).await?;
    if input.status == PublicationStatus::Published {
        require_public(&mut tx, &[id], &[row.current_revision_id]).await?;
    }
    tx.commit().await?;
    Ok(Json(row.response()))
}

async fn set_status(
    db: &mut PgConnection,
    actor: Actor,
    row: Record,
    status: PublicationStatus,
) -> Result<Record> {
    if status == PublicationStatus::Withdrawn && !actor.admin {
        return Err(FORBIDDEN);
    }
    let is_draft = row.status.as_deref() == Some("DRAFT");
    require(
        is_draft || status != PublicationStatus::Draft,
        "A published or withdrawn record cannot return to draft",
    )?;
    require(
        !is_draft || status != PublicationStatus::Withdrawn,
        "Only a published record can be withdrawn",
    )?;
    update_status(db, &[row.id], status)
        .await?
        .pop()
        .ok_or(NOT_FOUND)
}

async fn update_status(
    db: &mut PgConnection,
    ids: &[Uuid],
    status: PublicationStatus,
) -> Result<Vec<Record>> {
    Ok(sqlx::query_as(
        "update archive.objects set status=$1,updated_at=now() where id=any($2) returning *",
    )
    .bind(enum_text(&status))
    .bind(ids)
    .fetch_all(db)
    .await?)
}

async fn require_public(
    db: &mut PgConnection,
    ids: &[Uuid],
    revisions: &[Option<Uuid>],
) -> Result<()> {
    require(
        all_visible(db, Actor::default(), ids, revisions, true).await?,
        "Publish the required dependencies before publishing this record",
    )?;
    Ok(())
}

pub(crate) async fn publish_selected(
    db: &mut PgConnection,
    actor: Actor,
    kind: &str,
    id: Uuid,
    base: Uuid,
    selected: &[Uuid],
) -> Result<Vec<Record>> {
    // Resolve only pinned dependencies of the requested base, not arbitrary
    // revisions. Publishing a historical draft would also expose its current
    // revision, so every selected revision must still be current.
    let dependencies: Vec<(Uuid, Uuid)> = if selected.is_empty() {
        Vec::new()
    } else {
        sqlx::query_as(
            "with recursive refs(id, revision) as (
                 select object_id,id from archive.revisions where object_id=$1 and id=$2
                 union
                 select d.dependency_id,d.dependency_revision_id from refs
                 join archive.dependencies d on d.object_id=refs.id or d.revision_id=refs.revision
             )
             select id,revision from refs where id<>$1 and revision=any($3)",
        )
        .bind(id)
        .bind(base)
        .bind(selected)
        .fetch_all(&mut *db)
        .await?
    };
    let bases: HashMap<_, _> = dependencies.into_iter().chain([(id, base)]).collect();
    // A single object cannot be published at two different revisions.
    let selected_bases: HashSet<_> = bases.values().copied().collect();
    let ids: Vec<_> = bases.keys().copied().collect();
    let rows: Vec<Record> =
        sqlx::query_as("select * from archive.objects where id=any($1) order by id for update")
            .bind(&ids)
            .fetch_all(&mut *db)
            .await?;
    let target = rows
        .iter()
        .find(|row| row.id == id && row.kind == kind)
        .ok_or(NOT_FOUND)?;
    if !visible(db, actor, target.id, target.current_revision_id).await? {
        return Err(NOT_FOUND);
    }
    if target.current_revision_id != Some(base) {
        return Err(CONFLICT);
    }
    require(
        selected
            .iter()
            .all(|revision| selected_bases.contains(revision) && *revision != base),
        "Selected revisions must be current pinned dependencies of the target",
    )?;
    let (ids, revisions): (Vec<_>, Vec<_>) = rows
        .iter()
        .map(|row| (row.id, row.current_revision_id))
        .unzip();
    if !all_visible(db, actor, &ids, &revisions, false).await? {
        return Err(NOT_FOUND);
    }
    if rows
        .iter()
        .any(|row| row.current_revision_id != Some(bases[&row.id]))
    {
        return Err(CONFLICT);
    }
    if rows
        .iter()
        .any(|row| row.status.as_deref() == Some("WITHDRAWN"))
    {
        return Err(FORBIDDEN);
    }
    let (mut published, drafts): (Vec<_>, Vec<_>) = rows
        .into_iter()
        .partition(|row| row.status.as_deref() == Some("PUBLISHED"));
    if !drafts.is_empty() {
        let ids: Vec<_> = drafts.iter().map(|row| row.id).collect();
        published.extend(update_status(db, &ids, PublicationStatus::Published).await?);
        published.sort_by_key(|row| row.id);
    }
    require_public(db, &ids, &revisions).await?;
    Ok(published)
}

pub async fn history(
    State(app): State<App>,
    actor: Actor,
    Path((kind, id)): Path<(String, Uuid)>,
) -> Reply {
    if !versioned(&kind) {
        return Err(NOT_FOUND);
    }
    let mut db = app.pool()?.acquire().await?;
    record(&mut db, actor, &kind, id).await?;
    let rows: Vec<Revision> = sqlx::query_as(select_revision!(
        "where r.object_id=$1 order by r.version desc"
    ))
    .bind(id)
    .fetch_all(&mut *db)
    .await?;
    let mut items = Vec::new();
    for row in rows {
        if visible(&mut db, actor, id, Some(row.id)).await? {
            items.push(row.response(&mut db, actor).await?);
        }
    }
    Ok(Json(json!({"items":items})))
}

pub(crate) async fn question_solutions(
    db: &mut PgConnection,
    actor: Actor,
    revisions: &[Uuid],
) -> Result<Vec<Value>> {
    if revisions.is_empty() {
        return Ok(vec![]);
    }
    let ids: Vec<_> = revisions.iter().map(Uuid::to_string).collect();
    let solutions: Vec<Record> = sqlx::query_as(concat!(
        "select o.* from archive.objects o where o.kind='solutions' and o.data->>'question_revision_id'=any($4)
         and ", records::visible_predicate!(), " and ",
         records::dependencies_visible!("select o.id,o.current_revision_id"),
         " order by o.created_at,o.id",
    )).bind(actor.id).bind(actor.admin).bind(actor.reviewer).bind(&ids).fetch_all(&mut *db).await?;
    let ids: Vec<_> = solutions
        .iter()
        .filter_map(|row| row.current_revision_id)
        .collect();
    let revisions: Vec<Revision> = sqlx::query_as(select_revision!("where r.id=any($1)"))
        .bind(&ids)
        .fetch_all(&mut *db)
        .await?;
    let revisions: HashMap<_, _> = revisions.into_iter().map(|row| (row.id, row)).collect();
    let sources: Vec<(Uuid, Uuid)> = sqlx::query_as(concat!(
        "select s.revision_id,s.source_id from archive.revision_sources s
         join archive.objects o on o.id=s.source_id where s.revision_id=any($4) and ",
        records::visible_predicate!(),
        " and ",
        records::dependencies_visible!("select o.id,null::uuid"),
        " order by s.revision_id,s.position",
    ))
    .bind(actor.id)
    .bind(actor.admin)
    .bind(actor.reviewer)
    .bind(&ids)
    .fetch_all(db)
    .await?;
    let mut source_ids: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for (revision, source) in sources {
        source_ids.entry(revision).or_default().push(source);
    }
    solutions
        .into_iter()
        .map(|row| {
            let revision = revisions
                .get(&row.current_revision_id.ok_or(NOT_FOUND)?)
                .ok_or(NOT_FOUND)?;
            let mut value = row.response();
            value["current_revision"] =
                revision.projection(source_ids.remove(&revision.id).unwrap_or_default());
            Ok(value)
        })
        .collect()
}

pub async fn context(State(app): State<App>, actor: Actor, Path(id): Path<Uuid>) -> Reply {
    Ok(Json(context_for(&app, actor, id).await?))
}

pub(crate) async fn context_for(app: &App, actor: Actor, id: Uuid) -> Result<Value> {
    let mut db = app.pool()?.acquire().await?;
    let row = accessible(&mut db, actor, id).await?;
    let mut result = json!({});
    if row.kind != "questions" {
        let sources: Vec<_> = row
            .sources(&mut db, actor)
            .await?
            .iter()
            .map(Record::response)
            .collect();
        result["sources"] = json!(sources);
    }
    let mut paper_item_ids = Vec::new();
    match row.kind.as_str() {
        "papers" => {
            let paper: PaperContent = parse(row.snapshot())?;
            let ids: Vec<_> = paper
                .items()
                .filter_map(|item| item.question_revision_id)
                .collect();
            let questions: HashMap<Uuid, QuestionNode> =
                visible_question_contents(&mut db, actor, &ids)
                    .await?
                    .into_iter()
                    .map(|(id, content)| Ok((id, parse(content)?)))
                    .collect::<Result<_>>()?;
            paper_item_ids.extend(paper.items().map(|item| item.id.to_string()));
            result["statistics"] = json!(statistics(paper.items(), &questions));
            result["item_scores"] = json!(
                paper
                    .items()
                    .map(|item| {
                        let question = item.question_revision_id.and_then(|id| questions.get(&id));
                        (item.id, item.effective_score(question).0)
                    })
                    .collect::<HashMap<_, _>>()
            );
        }
        "questions" => {
            let question: QuestionNode = parse(row.content)?;
            let tags: HashSet<_> = question
                .nodes()
                .iter()
                .filter_map(|node| node.atomic())
                .flat_map(|atomic| &atomic.tag_ids)
                .collect();
            result["tag_ids"] = json!(tags);
            let mut tag_records = Vec::new();
            for id in tags {
                tag_records.push(record(&mut db, actor, "tags", *id).await?.response());
            }
            result["tags"] = json!(tag_records);
            let candidates: Vec<Revision> = sqlx::query_as(select_revision!("where o.kind='papers'
                and exists (select 1 from archive.dependencies d where d.revision_id=r.id and d.dependency_id=$1)
                order by r.object_id, exists (
                    select 1 from archive.dependencies d
                    where d.revision_id=r.id and d.dependency_id=$1 and d.dependency_revision_id=$2
                ) desc, r.version desc"))
                .bind(row.object_id).bind(id).fetch_all(&mut *db).await?;
            let ids: HashSet<Uuid> = sqlx::query_scalar::<_, Uuid>(
                "select id from archive.revisions where object_id=$1",
            )
            .bind(row.object_id)
            .fetch_all(&mut *db)
            .await?
            .into_iter()
            .collect();
            let mut papers = HashSet::new();
            let mut courses = HashSet::new();
            let mut appearances = Vec::new();
            for candidate in candidates {
                if papers.contains(&candidate.object_id)
                    || !visible(&mut db, actor, candidate.object_id, Some(candidate.id)).await?
                {
                    continue;
                }
                let paper: PaperContent = parse(candidate.snapshot())?;
                let start = appearances.len();
                appearances.extend(paper.items.into_iter().enumerate().filter_map(
                    |(position, item)| {
                        let question_revision_id =
                            item.question_revision_id.filter(|id| ids.contains(id))?;
                        Some(Appearance::Paper {
                            paper_id: candidate.object_id,
                            paper_revision_id: candidate.id,
                            paper_version: candidate.version,
                            course_id: paper.course_id,
                            name: paper.name.clone(),
                            item_id: item.id,
                            position,
                            number: item.number,
                            question_revision_id,
                        })
                    },
                ));
                if appearances.len() > start {
                    papers.insert(candidate.object_id);
                    courses.insert(paper.course_id);
                }
            }
            let answers = question_solutions(&mut db, actor, &[id]).await?;
            result["solutions"] = json!(answers);
            appearances
                .extend(assignments::question_appearances(&mut db, actor, row.object_id).await?);
            result["appearances"] = json!(appearances);
            result["course_ids"] = json!(courses);
        }
        _ => {}
    }
    let target = match row.kind.as_str() {
        "papers" => "PAPER_REVISION",
        "questions" => "QUESTION_REVISION",
        _ => "SOLUTION_REVISION",
    };
    audit_context(&mut db, actor, id, target, &paper_item_ids, &mut result).await?;
    Ok(result)
}

pub async fn auxiliary_context(
    State(app): State<App>,
    actor: Actor,
    Path((kind, id)): Path<(String, Uuid)>,
) -> Reply {
    let target = match kind.as_str() {
        "sources" => "SOURCE",
        "question-relations" => "QUESTION_RELATION",
        _ => return Err(NOT_FOUND),
    };
    let mut db = app.pool()?.acquire().await?;
    record(&mut db, actor, &kind, id).await?;
    let mut result = json!({});
    audit_context(&mut db, actor, id, target, &[], &mut result).await?;
    result["sources"] = json!([]);
    Ok(Json(result))
}

pub(crate) async fn audit_context(
    db: &mut PgConnection,
    actor: Actor,
    id: Uuid,
    target: &str,
    paper_item_ids: &[String],
    result: &mut Value,
) -> Result<()> {
    let related: Vec<Record> = sqlx::query_as(
        "select * from archive.objects where
         (kind='reviews' and (
           (data#>>'{target,type}'=$3 and data#>>'{target,target_id}'=$1)
           or ($3='PAPER_REVISION' and data#>>'{target,type}'='PAPER_ITEM' and data#>>'{target,target_id}'=any($2))
           or ($3='QUESTION_REVISION' and data#>>'{target,type}'='QUESTION_NODE' and data#>>'{target,question_revision_id}'=$1)
         ))
         or (kind='question-relations' and $3='QUESTION_REVISION' and
           (data->>'source_question_revision_id'=$1 or data->>'target_question_revision_id'=$1))
         order by created_at desc,id desc"
    ).bind(id.to_string()).bind(paper_item_ids).bind(target).fetch_all(&mut *db).await?;
    let (mut reviews, mut relations) = (Vec::new(), Vec::new());
    let mut decisions: HashMap<String, HashMap<String, HashMap<Uuid, String>>> = HashMap::new();
    for record in related {
        if !visible(db, actor, record.id, None).await? {
            continue;
        }
        match record.kind.as_str() {
            "reviews" => {
                decisions
                    .entry(
                        record.data["target"]["target_id"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned(),
                    )
                    .or_default()
                    .entry(
                        record.data["claim_type"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned(),
                    )
                    .or_default()
                    .entry(record.owner_id.ok_or(NOT_FOUND)?)
                    .or_insert_with(|| {
                        record.data["result"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned()
                    });
                reviews.push(record.response());
            }
            _ => relations.push(record.response()),
        }
    }
    let verification: HashMap<_, HashMap<_, _>> = decisions
        .into_iter()
        .map(|(target, claims)| {
            (
                target,
                claims
                    .into_iter()
                    .map(|(claim, reviewers)| {
                        let values: HashSet<_> = reviewers
                            .values()
                            .map(String::as_str)
                            .filter(|result| *result != "INCONCLUSIVE")
                            .collect();
                        let status = match (values.len(), values.iter().next()) {
                            (1, Some(&"APPROVED")) => "VERIFIED",
                            (1, Some(&"REJECTED")) => "REJECTED",
                            (1, Some(&"NEEDS_REVISION")) => "NEEDS_REVISION",
                            (0, _) => "INCONCLUSIVE",
                            _ => "DISPUTED",
                        };
                        (claim, status)
                    })
                    .collect(),
            )
        })
        .collect();
    result["reviews"] = json!(reviews);
    result["relations"] = json!(relations);
    result["verification_status"] = json!(verification);
    Ok(())
}

pub(crate) async fn history_page(
    db: &mut PgConnection,
    actor: Actor,
    id: Uuid,
    offset: i64,
) -> Result<Value> {
    let mut rows: Vec<Value> = sqlx::query_scalar(concat!(
        "select to_jsonb(r)-'content' from archive.revisions r
         join archive.objects o on o.id=r.object_id
         where o.id=$4 and ",
        records::visible_predicate!(),
        " and ",
        records::dependencies_visible!("select o.id,r.id"),
        " order by r.version desc limit 51 offset $5",
    ))
    .bind(actor.id)
    .bind(actor.admin)
    .bind(actor.reviewer)
    .bind(id)
    .bind(offset)
    .fetch_all(db)
    .await?;
    let next = (rows.len() > 50).then(|| offset.saturating_add(50));
    rows.truncate(50);
    Ok(json!({"items":rows,"next_offset":next}))
}

pub(crate) async fn public_dependencies(
    db: &mut PgConnection,
    revision: &Revision,
) -> Result<bool> {
    let refs: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "select dependency_id,dependency_revision_id from archive.dependencies
         where object_id=$1 or revision_id=$2",
    )
    .bind(revision.object_id)
    .bind(revision.id)
    .fetch_all(&mut *db)
    .await?;
    let (objects, revisions): (Vec<_>, Vec<_>) = refs.into_iter().unzip();
    all_visible(db, Actor::default(), &objects, &revisions, true).await
}

pub(crate) async fn visible_solution_targets(
    db: &mut PgConnection,
    actor: Actor,
    revisions: &[Uuid],
) -> Result<HashSet<(Uuid, Uuid)>> {
    let ids: Vec<_> = revisions.iter().map(Uuid::to_string).collect();
    let rows = sqlx::query_as(concat!(
        "select (o.data->>'question_revision_id')::uuid,(o.data->>'question_node_id')::uuid
         from archive.objects o where o.kind='solutions' and o.data->>'question_revision_id'=any($4)
         and ",
        records::visible_predicate!(),
        " and ",
        records::dependencies_visible!("select o.id,o.current_revision_id"),
    ))
    .bind(actor.id)
    .bind(actor.admin)
    .bind(actor.reviewer)
    .bind(ids)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().collect())
}

#[derive(sqlx::FromRow)]
struct ReferencedRevision {
    ref_id: Uuid,
    pinned: bool,
    #[sqlx(flatten)]
    revision: Revision,
}

pub(crate) async fn visible_revisions(
    db: &mut PgConnection,
    actor: Actor,
    requests: HashSet<(Uuid, bool)>,
) -> Result<HashMap<(Uuid, bool), Revision>> {
    if requests.is_empty() {
        return Ok(HashMap::new());
    }
    let (ids, pinned): (Vec<_>, Vec<_>) = requests.into_iter().unzip();
    let rows: Vec<ReferencedRevision> = sqlx::query_as(concat!(
        "select q.ref_id,q.pinned,r.*,o.kind
         from unnest($4::uuid[],$5::bool[]) q(ref_id,pinned)
         join archive.revisions r on q.pinned and r.id=q.ref_id or not q.pinned and r.object_id=q.ref_id
         join archive.objects o on o.id=r.object_id
         where (q.pinned or o.current_revision_id=r.id)
         and ", records::visible_predicate!(), " and ",
        records::dependencies_visible!("select o.id,r.id")
    )).bind(actor.id).bind(actor.admin).bind(actor.reviewer).bind(ids).bind(pinned).fetch_all(db).await?;
    Ok(rows
        .into_iter()
        .map(|row| ((row.ref_id, row.pinned), row.revision))
        .collect())
}
