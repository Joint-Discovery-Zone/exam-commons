use super::*;
use axum::extract::{Path, Query, State};
use chrono::{DateTime, Utc};
use exam_commons_domain::*;
use serde::{Deserialize, de::DeserializeOwned};
use sqlx::{FromRow, PgConnection, Row};
use std::collections::HashSet;

pub const KINDS: &[&str] = &[
    "questions",
    "papers",
    "solutions",
    "tags",
    "sources",
    "reviews",
    "question-relations",
    "assets",
];

pub type Dependency = (Uuid, Option<Uuid>);

pub fn versioned(kind: &str) -> bool {
    matches!(kind, "papers" | "questions" | "solutions")
}

pub fn counted_list(kind: &str) -> bool {
    matches!(kind, "papers" | "questions")
}

pub fn check_kind(kind: &str) -> Result<()> {
    KINDS.contains(&kind).then_some(()).ok_or(NOT_FOUND)
}

#[derive(sqlx::FromRow)]
pub struct Record {
    pub id: Uuid,
    pub kind: String,
    pub owner_id: Option<Uuid>,
    pub current_revision_id: Option<Uuid>,
    pub status: Option<String>,
    pub access_level: String,
    pub data: Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Record {
    pub fn response(&self) -> Value {
        let mut value = self.data.clone();
        value["id"] = json!(self.id);
        value["created_at"] = json!(self.created_at);
        if let Some(owner) = self.owner_id {
            let owner_key = match self.kind.as_str() {
                "sources" => "contributor_id",
                "reviews" => "reviewer_id",
                "assets" => "uploaded_by",
                _ => "created_by",
            };
            value[owner_key] = json!(owner);
        }
        if let Some(revision) = self.current_revision_id {
            value["current_revision_id"] = json!(revision);
            value["status"] = json!(self.status);
        }
        if self.current_revision_id.is_some() || self.kind == "tags" {
            value["updated_at"] = json!(self.updated_at);
        }
        value
    }
}

macro_rules! visible_predicate {
    () => {
        $crate::records::visible_predicate!("$1", "$2", "$3")
    };
    ($actor:literal, $admin:literal, $reviewer:literal) => {
        concat!(
            "(case when o.kind='reviews' and o.data#>>'{target,type}'='ASSIGNMENT' then exists (
                select 1 from archive.assignments a where a.id=(o.data#>>'{target,target_id}')::uuid
                and a.is_public and a.updated_at=(o.data->>'assignment_updated_at')::timestamptz
             ) else true end) AND (",
            $admin,
            " OR o.owner_id = ",
            $actor,
            " OR (
            (o.status IS NULL OR o.status = 'PUBLISHED' OR (",
            $actor,
            " IS NOT NULL AND o.status = 'DRAFT')) AND
            (o.access_level = 'PUBLIC' OR (o.access_level = 'REGISTERED' AND ",
            $actor,
            " IS NOT NULL)
            OR (o.access_level = 'REVIEWER' AND ",
            $reviewer,
            "))))"
        )
    };
}
pub(crate) use visible_predicate;

// A paper can be read without its pinned questions. The exception applies only
// to the paper being read, not to other records that depend on it.
macro_rules! dependencies_visible {
    ($seed:literal) => {
        $crate::records::dependencies_visible!($seed, "false")
    };
    ($seed:literal, $require_paper_questions:literal) => {
        concat!(
            "not exists (
                with recursive refs(id, revision, is_root) as (select seed.*, true from (",
            $seed,
            ") seed
                union select d.dependency_id, d.dependency_revision_id, false from refs
                join archive.dependencies d on d.object_id = refs.id or d.revision_id = refs.revision
                where ", $require_paper_questions, " or not refs.is_root
                    or d.revision_id is null or d.dependency_revision_id is null
                    or not exists (
                        select 1 from archive.objects paper join archive.objects question on question.id = d.dependency_id
                        where paper.id = refs.id and paper.kind = 'papers' and question.kind = 'questions'
                    )
                ) select 1 from refs join archive.objects o using (id) where not coalesce(",
            $crate::records::visible_predicate!(),
            ", false))"
        )
    };
}
pub(crate) use dependencies_visible;

pub async fn visible(
    db: &mut PgConnection,
    actor: Actor,
    id: Uuid,
    revision: Option<Uuid>,
) -> Result<bool> {
    all_visible(db, actor, &[id], &[revision], false).await
}

pub(crate) async fn all_visible(
    db: &mut PgConnection,
    actor: Actor,
    object_ids: &[Uuid],
    revision_ids: &[Option<Uuid>],
    require_paper_questions: bool,
) -> Result<bool> {
    let sql = concat!(
        "select ",
        dependencies_visible!("select * from unnest($4::uuid[], $5::uuid[])", "$6"),
    );
    Ok(sqlx::query_scalar(sql)
        .bind(actor.id)
        .bind(actor.admin)
        .bind(actor.reviewer)
        .bind(object_ids)
        .bind(revision_ids)
        .bind(require_paper_questions)
        .fetch_one(db)
        .await?)
}

pub async fn record(db: &mut PgConnection, actor: Actor, kind: &str, id: Uuid) -> Result<Record> {
    let row: Record = sqlx::query_as("select * from archive.objects where kind=$1 and id=$2")
        .bind(kind)
        .bind(id)
        .fetch_optional(&mut *db)
        .await?
        .ok_or(NOT_FOUND)?;
    if !visible(db, actor, id, row.current_revision_id).await? {
        return Err(NOT_FOUND);
    }
    Ok(row)
}

pub fn parse<T: DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|error| {
        // Return a concise, actionable field/type error, without internal errors or credentials.
        ApiError::invalid_json(error)
    })
}

impl ApiError {
    fn invalid_json(error: serde_json::Error) -> Self {
        eprintln!("Invalid request shape: {error}");
        Self(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid fields; check the OpenAPI request schema",
        )
    }
}

#[derive(Deserialize, Default)]
pub struct Filters {
    q: Option<String>,
    course: Option<String>,
    course_id: Option<Uuid>,
    year: Option<i32>,
    term: Option<CourseTerm>,
    periods: Option<String>,
    include_history: Option<bool>,
    paper_kind: Option<PaperKind>,
    paper_kinds: Option<String>,
    publication_statuses: Option<String>,
    question_revision_id: Option<Uuid>,
    target_id: Option<Uuid>,
    tag_id: Option<Uuid>,
    owner_id: Option<Uuid>,
    include_drafts: Option<bool>,
    limit: Option<i64>,
    offset: Option<i64>,
}

pub async fn list(
    State(app): State<App>,
    actor: Actor,
    Path(kind): Path<String>,
    Query(filters): Query<Filters>,
) -> Reply {
    check_kind(&kind)?;
    courses::validate_year(filters.year)?;
    courses::validate_periods(filters.periods.as_deref())?;
    let history = filters.include_history.unwrap_or(false);
    require(
        !history || (kind == "papers" && filters.course_id.is_some()),
        "include_history requires a paper search with course_id",
    )?;
    if let Some(kinds) = &filters.paper_kinds {
        for kind in kinds.split(',') {
            PaperKind::deserialize(Value::from(kind)).map_err(|_| "Invalid paper_kinds")?;
        }
    }
    let mut db = app.pool()?.acquire().await?;
    macro_rules! filtered {
        () => { concat!("from archive.objects o left join archive.revisions r on r.id=o.current_revision_id
        left join archive.courses c on c.id=r.course_id
        left join archive.departments d on d.id=c.department_id
        left join archive.institutions i on i.id=d.institution_id
        where ", visible_predicate!(), " and o.kind=$4
        and ($5::text is null or strpos(lower(coalesce(r.content, o.data)::text), lower($5)) > 0
            or strpos(lower(concat_ws(' ', c.name,c.code,d.name,i.name)),lower($5)) > 0)
        and ($6::text is null or strpos(lower(c.name),lower($6)) > 0)
        and ($7::integer is null or c.year=$7)
        and ($19::text is null or c.term=$19)
        and ($21::text is null or (c.year::text || '-' || c.term) = any(string_to_array($21, ',')))
        and ($8::text is null or (o.kind='papers' and r.content->>'kind'=$8))
        and ($9::text is null or o.data->>'question_revision_id'=$9
            or o.data->>'source_question_revision_id'=$9 or o.data->>'target_question_revision_id'=$9
            or o.data#>>'{target,question_revision_id}'=$9)
        and ($10::text is null or o.data#>>'{target,target_id}'=$10)
        and ($11::text is null or jsonb_path_query_array(r.content, '$.**.tag_ids[*]') ? $11)
        and ($12::uuid is null or o.owner_id=$12)
        and ($13::uuid is null or r.course_id=$13 or ($20 and r.course_id in (
            select other.id from archive.courses base join archive.courses other
              on other.name=base.name or other.code=base.code
            where base.id=$13)))
        and ($15 or o.status is distinct from 'DRAFT')
        and ($16::text is null or (o.kind='papers' and r.content->>'kind' = any(string_to_array($16, ','))))
        and ($17::text is null or o.status = any(string_to_array($17, ',')))
        and ", dependencies_visible!("select o.id, o.current_revision_id")) };
    }
    let counted = counted_list(&kind);
    let query = if counted {
        // Count and page the same visible IDs in one snapshot, including when the page is empty.
        concat!(
            "with matching as (select o.id, o.created_at ",
            filtered!(),
            "), totals as (select count(*) as total_count from matching),
                page as (select id, created_at from matching order by created_at desc, id limit $18 offset $14)
            select o.*, totals.total_count from totals
                left join page on true left join archive.objects o on o.id=page.id
            order by page.created_at desc, page.id"
        )
    } else {
        concat!(
            "select o.*, null::bigint as total_count ",
            filtered!(),
            " order by o.created_at desc, o.id limit $18 offset $14"
        )
    };
    let limit = filters.limit.unwrap_or(30).clamp(1, 100);
    let offset = filters.offset.unwrap_or(0).max(0);
    let rows = sqlx::query(query)
        .bind(actor.id)
        .bind(actor.admin)
        .bind(actor.reviewer)
        .bind(&kind)
        .bind(&filters.q)
        .bind(&filters.course)
        .bind(filters.year)
        .bind(filters.paper_kind.map(|kind| enum_text(&kind)))
        .bind(filters.question_revision_id.map(|id| id.to_string()))
        .bind(filters.target_id.map(|id| id.to_string()))
        .bind(filters.tag_id.map(|id| id.to_string()))
        .bind(filters.owner_id)
        .bind(filters.course_id)
        .bind(offset)
        .bind(filters.include_drafts.unwrap_or(true))
        .bind(&filters.paper_kinds)
        .bind(&filters.publication_statuses)
        .bind(limit + i64::from(!counted))
        .bind(filters.term.as_ref().map(enum_text))
        .bind(history)
        .bind(&filters.periods)
        .fetch_all(&mut *db)
        .await?;
    let total_count: Option<i64> = match rows.first() {
        Some(row) => row.try_get("total_count")?,
        None => None,
    };
    let next = offset.saturating_add(limit);
    let has_more = total_count.map_or(rows.len() > limit as usize, |total| next < total);
    let mut items = Vec::new();
    for row in rows.iter().take(limit as usize) {
        if row.try_get::<Option<Uuid>, _>("id")?.is_some() {
            items.push(with_current(&mut db, actor, &Record::from_row(row)?).await?);
        }
    }
    let mut page = json!({"items":items,"next_offset":has_more.then_some(next)});
    if let Some(total) = total_count {
        page["total_count"] = json!(total);
    }
    Ok(Json(page))
}

async fn with_current(db: &mut PgConnection, actor: Actor, row: &Record) -> Result<Value> {
    let mut value = row.response();
    if let Some(id) = row.current_revision_id {
        let revision = versions::load(db, id).await?;
        value["current_revision"] = revision.response(db, actor).await?;
    }
    Ok(value)
}

pub async fn get(
    State(app): State<App>,
    actor: Actor,
    Path((kind, id)): Path<(String, Uuid)>,
) -> Reply {
    check_kind(&kind)?;
    let mut db = app.pool()?.acquire().await?;
    let row = record(&mut db, actor, &kind, id).await?;
    Ok(Json(with_current(&mut db, actor, &row).await?))
}

pub fn enum_text(value: &impl serde::Serialize) -> String {
    json!(value).as_str().unwrap_or_default().to_owned()
}

pub async fn create(
    State(app): State<App>,
    actor: Actor,
    Path(kind): Path<String>,
    Json(value): Json<Value>,
) -> Result<(StatusCode, Json<Value>)> {
    check_kind(&kind)?;
    actor.require()?;
    let mut tx = begin_write(&app, actor).await?;
    let response = create_in(&app, &mut tx, actor, &kind, value).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(response)))
}

pub(crate) async fn create_in(
    app: &App,
    db: &mut PgConnection,
    actor: Actor,
    kind: &str,
    value: Value,
) -> Result<Value> {
    check_kind(kind)?;
    let owner = actor.require()?;
    if kind == "questions" {
        return Err(ApiError(
            StatusCode::METHOD_NOT_ALLOWED,
            "Import new questions when creating a paper or saving an assignment",
        ));
    }
    let id = Uuid::new_v4();
    if versioned(kind) {
        return versions::create(db, actor, kind, id, value).await;
    }
    let (value, access, deps) = validate(app, db, actor, kind, value).await?;
    let row: Record = sqlx::query_as("insert into archive.objects(id,kind,owner_id,data,access_level) values ($1,$2,$3,$4,$5) returning *")
        .bind(id).bind(kind).bind(owner).bind(value).bind(access).fetch_one(&mut *db).await?;
    dependencies(db, Some(id), None, &deps).await?;
    Ok(row.response())
}

pub async fn dependencies(
    db: &mut PgConnection,
    object: Option<Uuid>,
    revision: Option<Uuid>,
    refs: &HashSet<Dependency>,
) -> Result<()> {
    for (id, pinned) in refs {
        sqlx::query("insert into archive.dependencies(object_id,revision_id,dependency_id,dependency_revision_id) values ($1,$2,$3,$4)")
            .bind(object).bind(revision).bind(id).bind(pinned).execute(&mut *db).await?;
    }
    Ok(())
}

async fn validate(
    app: &App,
    db: &mut PgConnection,
    actor: Actor,
    kind: &str,
    value: Value,
) -> Result<(Value, String, HashSet<Dependency>)> {
    let mut deps = HashSet::new();
    let mut access = "PUBLIC".to_string();
    let data = match kind {
        "tags" => {
            use unicode_normalization::UnicodeNormalization;
            let mut tag: TagInput = parse(value)?;
            tag.name = tag
                .name
                .nfkc()
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            require(
                !tag.name.is_empty() && tag.name.chars().count() <= 100,
                "Invalid tag name",
            )?;
            json!(tag)
        }
        "sources" => {
            let source: SourceInput = parse(value)?;
            require(!source.name.trim().is_empty(), "Source requires a name")?;
            access = enum_text(&source.access_level);
            require(unique(&source.asset_ids), "Duplicate asset reference")?;
            for id in &source.asset_ids {
                let asset = record(db, actor, "assets", *id).await?;
                require(
                    access_rank(&asset.access_level) >= access_rank(&access),
                    "An asset cannot be more public than its source",
                )?;
                deps.insert((*id, None));
            }
            json!(source)
        }
        "reviews" => {
            if !actor.reviewer {
                return Err(FORBIDDEN);
            }
            let review: ReviewInput = parse(value)?;
            if review.target.r#type == TargetType::Assignment {
                require(
                    review.target.question_revision_id.is_none(),
                    "Invalid target revision ID",
                )?;
                let updated_at = sqlx::query_scalar::<_, chrono::DateTime<chrono::Utc>>(
                    "select updated_at from archive.assignments where id=$1 and is_public for share",
                )
                .bind(review.target.target_id)
                .fetch_optional(&mut *db)
                .await?
                .ok_or(NOT_FOUND)?;
                let mut data = json!(review);
                data["assignment_updated_at"] = json!(updated_at);
                data
            } else {
                deps.insert(target(db, actor, &review.target).await?);
                json!(review)
            }
        }
        "question-relations" => {
            let relation: RelationInput = parse(value)?;
            require(
                (
                    relation.source_question_revision_id,
                    relation.source_question_node_id,
                ) != (
                    relation.target_question_revision_id,
                    relation.target_question_node_id,
                ),
                "A relation must connect distinct targets",
            )?;
            for (id, node) in [
                (
                    relation.source_question_revision_id,
                    relation.source_question_node_id,
                ),
                (
                    relation.target_question_revision_id,
                    relation.target_question_node_id,
                ),
            ] {
                let (revision, question) = versions::question(db, actor, id).await?;
                require(
                    node.is_none_or(|id| question.nodes().iter().any(|node| node.id == id)),
                    "Unknown relation node",
                )?;
                deps.insert((revision.object_id, Some(revision.id)));
            }
            json!(relation)
        }
        "assets" if value.get("url").is_some() => {
            let mut asset: ExternalAssetInput = parse(value)?;
            asset.url = accounts::external_url(&asset.url)?;
            access = enum_text(&asset.access_level);
            json!(asset)
        }
        "assets" => {
            let (asset, upload_id) = accounts::confirm_upload(app, db, actor, value).await?;
            if let Some(id) = asset.derived_from_id {
                record(db, actor, "assets", id).await?;
                deps.insert((id, None));
            }
            access = enum_text(&asset.access_level);
            let mut asset = json!(asset);
            asset["storage_key"] = json!(upload_id);
            asset
        }
        _ => return Err(NOT_FOUND),
    };
    Ok((data, access, deps))
}

fn access_rank(access: &str) -> u8 {
    match access {
        "PUBLIC" => 0,
        "REGISTERED" => 1,
        "REVIEWER" => 2,
        _ => 3,
    }
}

async fn target(db: &mut PgConnection, actor: Actor, target: &TargetRef) -> Result<Dependency> {
    require(
        (target.r#type == TargetType::QuestionNode) == target.question_revision_id.is_some(),
        "Invalid target revision ID",
    )?;
    let id = target.target_id;
    match target.r#type {
        TargetType::Source | TargetType::QuestionRelation => {
            let kind = if target.r#type == TargetType::Source {
                "sources"
            } else {
                "question-relations"
            };
            record(db, actor, kind, id).await?;
            Ok((id, None))
        }
        TargetType::QuestionNode => {
            let (revision, root) =
                versions::question(db, actor, target.question_revision_id.ok_or(NOT_FOUND)?)
                    .await?;
            require(
                root.nodes().iter().any(|node| node.id == id),
                "Unknown question node",
            )?;
            Ok((revision.object_id, Some(revision.id)))
        }
        kind => {
            let (revision_id, expected) = match kind {
                TargetType::PaperItem => {
                    let revision_id: Uuid = sqlx::query_scalar(
                        "select revision_id from archive.targets where id=$1 and kind=$2",
                    )
                    .bind(id)
                    .bind(enum_text(&kind))
                    .fetch_optional(&mut *db)
                    .await?
                    .ok_or(NOT_FOUND)?;
                    (revision_id, "papers")
                }
                TargetType::QuestionRevision => (id, "questions"),
                TargetType::PaperRevision => (id, "papers"),
                TargetType::SolutionRevision => (id, "solutions"),
                _ => return Err(NOT_FOUND),
            };
            let revision = versions::accessible(db, actor, revision_id).await?;
            require(
                revision.kind == expected,
                "Target type does not match the revision",
            )?;
            Ok((revision.object_id, Some(revision.id)))
        }
    }
}

#[derive(Deserialize)]
pub struct TagScope {
    course: Option<String>,
    course_id: Option<Uuid>,
    year: Option<i32>,
    term: Option<CourseTerm>,
}

pub async fn tag_statistics(
    State(app): State<App>,
    actor: Actor,
    Path(id): Path<Uuid>,
    Query(scope): Query<TagScope>,
) -> Reply {
    let mut db = app.pool()?.acquire().await?;
    courses::validate_year(scope.year)?;
    record(&mut db, actor, "tags", id).await?;
    let tagged: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "select r.object_id,r.id from archive.revisions r
         join archive.dependencies d on d.revision_id=r.id where d.dependency_id=$1",
    )
    .bind(id)
    .fetch_all(&mut *db)
    .await?;
    let mut current = 0;
    let mut revisions = HashSet::new();
    for (question, revision) in tagged {
        if !visible(&mut db, actor, question, Some(revision)).await? {
            continue;
        }
        revisions.insert(revision);
        let is_current: bool =
            sqlx::query_scalar("select current_revision_id=$2 from archive.objects where id=$1")
                .bind(question)
                .bind(revision)
                .fetch_one(&mut *db)
                .await?;
        current += usize::from(is_current);
    }
    let papers: Vec<(Uuid, Uuid, Value, Option<Uuid>)> = sqlx::query_as(
        "select o.id,r.id,r.content,r.course_id from archive.objects o
         join archive.revisions r on r.id=o.current_revision_id
         left join archive.courses c on c.id=r.course_id
         where o.kind='papers'
           and ($1::text is null or strpos(lower(c.name),lower($1))>0)
           and ($2::integer is null or c.year=$2)
           and ($4::text is null or c.term=$4)
           and ($3::uuid is null or r.course_id=$3)",
    )
    .bind(scope.course)
    .bind(scope.year)
    .bind(scope.course_id)
    .bind(scope.term.as_ref().map(enum_text))
    .fetch_all(&mut *db)
    .await?;
    let (mut sample_count, mut paper_count, mut appearance_count) = (0, 0, 0);
    for (paper, revision, content, course_id) in papers {
        if !visible(&mut db, actor, paper, Some(revision)).await? {
            continue;
        }
        let paper: PaperContent = parse(versions::paper_snapshot(content, course_id))?;
        let appearances = paper
            .items()
            .filter(|item| {
                item.question_revision_id
                    .is_some_and(|revision| revisions.contains(&revision))
            })
            .count();
        paper_count += usize::from(appearances > 0);
        appearance_count += appearances;
        sample_count += 1;
    }
    let frequency = (sample_count > 0).then(|| paper_count as f64 / sample_count as f64);
    Ok(Json(
        json!({"question_count":current,"appearance_count":appearance_count,
        "paper_count":paper_count,"sample_count":sample_count,"exam_frequency":frequency}),
    ))
}
