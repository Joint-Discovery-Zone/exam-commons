use super::*;
use axum::extract::{Path, Query, State};
use exam_commons_domain::{
    OptionLayout, PublicationStatus, paper_item_references, require, unique,
};
use serde::Deserialize;
use sqlx::PgConnection;
use std::collections::{HashMap, HashSet};
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AssignmentItem {
    id: Uuid,
    number: Option<String>,
    question_revision_id: Uuid,
    #[serde(default)]
    option_layouts: Vec<OptionLayout>,
    notes: Option<String>,
}

#[derive(sqlx::FromRow)]
struct AssignmentAppearance {
    assignment_id: Uuid,
    name: String,
    item_id: Uuid,
    position: i32,
    number: Option<String>,
    question_revision_id: Uuid,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AssignmentInput {
    name: String,
    course_id: Uuid,
    #[serde(default)]
    is_public: bool,
    body: String,
    items: Vec<AssignmentItem>,
    source_ids: Option<Vec<Uuid>>,
    #[serde(default)]
    new_questions: Vec<versions::NewQuestion>,
}

#[derive(Deserialize)]
pub struct Filters {
    q: Option<String>,
    mine: Option<bool>,
    course_id: Option<Uuid>,
    periods: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
}

pub async fn list(State(app): State<App>, actor: Actor, Query(filters): Query<Filters>) -> Reply {
    courses::validate_periods(filters.periods.as_deref())?;
    let mine = filters.mine.unwrap_or(false);
    let owner = if mine { Some(actor.require()?) } else { None };
    let limit = filters.limit.unwrap_or(30).clamp(1, 100);
    let offset = filters.offset.unwrap_or_default().max(0);
    let rows: Vec<Value> = sqlx::query_scalar(
        "select to_jsonb(a) - 'body' from archive.assignments a
         left join archive.courses c on c.id=a.course_id
         where (case when $1::uuid is null then a.is_public else a.created_by = $1 end)
           and strpos(lower(a.name), lower($2)) > 0
           and ($5::uuid is null or exists (
               select 1 from archive.courses base where base.id=$5
               and c.department_id=base.department_id
               and (c.name=base.name or c.code=base.code)))
           and ($6::text is null or (c.year::text || '-' || c.term) = any(string_to_array($6, ',')))
         order by a.updated_at desc, a.id desc limit $3 offset $4",
    )
    .bind(owner)
    .bind(filters.q.unwrap_or_default().trim())
    .bind(limit + 1)
    .bind(offset)
    .bind(filters.course_id)
    .bind(filters.periods)
    .fetch_all(app.pool()?)
    .await?;
    let next_offset = (rows.len() as i64 > limit).then(|| offset.saturating_add(limit));
    Ok(Json(
        json!({"items": rows.into_iter().take(limit as usize).collect::<Vec<_>>(),
        "next_offset": next_offset}),
    ))
}

pub(crate) async fn detail(db: &mut PgConnection, actor: Actor, id: Uuid) -> Result<Value> {
    let mut result: Value = sqlx::query_scalar(
        "select to_jsonb(a) || jsonb_build_object('items', (
             select coalesce(jsonb_agg(to_jsonb(i) - 'assignment_id' - 'position' order by position), '[]')
             from archive.assignment_items i where i.assignment_id = a.id
         )) from archive.assignments a
         where a.id = $1 and (a.is_public or a.created_by = $2)",
    )
    .bind(id)
    .bind(actor.id)
    .fetch_optional(&mut *db)
    .await?
    .ok_or(NOT_FOUND)?;
    let sources = visible_sources(db, actor, id).await?;
    result["source_ids"] = json!(sources.iter().map(|source| source.id).collect::<Vec<_>>());
    Ok(result)
}

pub async fn read(State(app): State<App>, actor: Actor, Path(id): Path<Uuid>) -> Reply {
    let mut tx = app.pool()?.begin().await?;
    sqlx::query("set transaction isolation level repeatable read read only")
        .execute(&mut *tx)
        .await?;
    let result = detail(&mut tx, actor, id).await?;
    tx.commit().await?;
    Ok(Json(result))
}

pub async fn question_appearances(
    db: &mut PgConnection,
    actor: Actor,
    question_id: Uuid,
) -> Result<Vec<versions::Appearance>> {
    let rows: Vec<AssignmentAppearance> = sqlx::query_as(
        "select a.id as assignment_id, a.name, i.id as item_id,
                i.position, i.number, i.question_revision_id
         from archive.revisions r
         join archive.assignment_items i on i.question_revision_id = r.id
         join archive.assignments a on a.id = i.assignment_id
         where r.object_id = $1 and (a.is_public or a.created_by = $2)
         order by a.updated_at desc, a.id desc, i.position",
    )
    .bind(question_id)
    .bind(actor.id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|row| versions::Appearance::Assignment {
            assignment_id: row.assignment_id,
            name: row.name,
            item_id: row.item_id,
            position: row.position,
            number: row.number,
            question_revision_id: row.question_revision_id,
        })
        .collect())
}

pub(crate) async fn visible_sources(
    db: &mut PgConnection,
    actor: Actor,
    id: Uuid,
) -> Result<Vec<records::Record>> {
    let linked: Vec<records::Record> = sqlx::query_as(
        "select o.* from archive.assignment_sources s join archive.objects o on o.id=s.source_id
         where s.assignment_id=$1 order by s.position",
    )
    .bind(id)
    .fetch_all(&mut *db)
    .await?;
    let mut sources = Vec::new();
    for source in linked {
        if records::visible(db, actor, source.id, None).await? {
            sources.push(source);
        }
    }
    Ok(sources)
}

pub async fn context(State(app): State<App>, actor: Actor, Path(id): Path<Uuid>) -> Reply {
    let mut tx = app.pool()?.begin().await?;
    sqlx::query_scalar::<_, Uuid>(
        "select id from archive.assignments where id=$1 and is_public for share",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(NOT_FOUND)?;
    let sources = visible_sources(&mut tx, actor, id).await?;
    let mut context =
        json!({"sources":sources.iter().map(records::Record::response).collect::<Vec<_>>()});
    versions::audit_context(&mut tx, actor, id, "ASSIGNMENT", &[], &mut context).await?;
    tx.commit().await?;
    Ok(Json(context))
}

pub async fn create(
    State(app): State<App>,
    actor: Actor,
    Json(input): Json<AssignmentInput>,
) -> Result<Response> {
    save(&app, actor, None, input).await
}

pub async fn update(
    State(app): State<App>,
    actor: Actor,
    Path(id): Path<Uuid>,
    Json(input): Json<AssignmentInput>,
) -> Result<Response> {
    save(&app, actor, Some(id), input).await
}

async fn save(
    app: &App,
    actor: Actor,
    existing: Option<Uuid>,
    input: AssignmentInput,
) -> Result<Response> {
    let mut tx = begin_write(app, actor).await?;
    let result = save_in(&mut tx, actor, existing, input).await?;
    tx.commit().await?;
    Ok((
        if existing.is_some() {
            StatusCode::OK
        } else {
            StatusCode::CREATED
        },
        Json(result),
    )
        .into_response())
}

pub(crate) async fn save_in(
    db: &mut PgConnection,
    actor: Actor,
    existing: Option<Uuid>,
    input: AssignmentInput,
) -> Result<Value> {
    let owner = actor.require()?;
    let id = existing.unwrap_or_else(Uuid::new_v4);
    if existing.is_some() {
        sqlx::query_scalar::<_, Uuid>(
            "select id from archive.assignments where id = $1 and created_by = $2 for update",
        )
        .bind(id)
        .bind(owner)
        .fetch_optional(&mut *db)
        .await?
        .ok_or(NOT_FOUND)?;
    }
    let name = input.name.trim();
    require(!name.is_empty(), "Assignment name is required")?;
    courses::read(db, input.course_id).await?;
    let order: Vec<_> = paper_item_references(&input.body)
        .into_iter()
        .map(|(_, id)| id)
        .collect();
    let item_count = input.items.len();
    let mut items: HashMap<_, _> = input
        .items
        .into_iter()
        .map(|item| (item.id, item))
        .collect();
    require(
        !order.is_empty()
            && unique(order.iter())
            && order.len() == item_count
            && item_count == items.len()
            && order.iter().all(|id| items.contains_key(id)),
        "Every assignment item must be embedded exactly once",
    )?;
    let referenced: HashSet<_> = items
        .values()
        .map(|item| item.question_revision_id)
        .collect();
    versions::import_questions(
        db,
        actor,
        &referenced,
        input.new_questions,
        PublicationStatus::Published,
    )
    .await?;
    let questions = versions::required_questions(db, Actor::default(), referenced).await?;
    for item in items.values() {
        OptionLayout::validate_all(&item.option_layouts, &questions[&item.question_revision_id])?;
    }
    if existing.is_some() {
        sqlx::query(
            "update archive.assignments set name = $2, course_id = $3, is_public = $4, body = $5,
             updated_at = clock_timestamp() where id = $1",
        )
        .bind(id)
        .bind(name)
        .bind(input.course_id)
        .bind(input.is_public)
        .bind(&input.body)
        .execute(&mut *db)
        .await?;
        sqlx::query("delete from archive.assignment_items where assignment_id = $1")
            .bind(id)
            .execute(&mut *db)
            .await?;
    } else {
        sqlx::query(
            "insert into archive.assignments (id, name, course_id, is_public, body, created_by)
             values ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(name)
        .bind(input.course_id)
        .bind(input.is_public)
        .bind(&input.body)
        .bind(owner)
        .execute(&mut *db)
        .await?;
    }
    for (position, item_id) in order.into_iter().enumerate() {
        let item = items.remove(&item_id).expect("validated item order");
        sqlx::query(
            "insert into archive.assignment_items
             (assignment_id, id, position, number, question_revision_id, option_layouts, notes)
             values ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(item.id)
        .bind(position as i32)
        .bind(item.number)
        .bind(item.question_revision_id)
        .bind(json!(item.option_layouts))
        .bind(item.notes)
        .execute(&mut *db)
        .await?;
    }
    if let Some(ids) = input.source_ids {
        versions::check_sources(db, actor, &ids).await?;
        sqlx::query("delete from archive.assignment_sources where assignment_id=$1")
            .bind(id)
            .execute(&mut *db)
            .await?;
        sqlx::query(
            "insert into archive.assignment_sources(assignment_id, source_id, position)
             select $1, source_id, position from unnest($2::uuid[]) with ordinality as linked(source_id, position)",
        )
        .bind(id)
        .bind(ids)
        .execute(&mut *db)
        .await?;
    }
    detail(db, actor, id).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Visibility {
    is_public: bool,
}

pub async fn set_visibility(
    State(app): State<App>,
    actor: Actor,
    Path(id): Path<Uuid>,
    Json(input): Json<Visibility>,
) -> Reply {
    let owner = actor.require()?;
    let mut tx = begin_write(&app, actor).await?;
    let is_public: bool = sqlx::query_scalar(
        "update archive.assignments set is_public = $3,
         updated_at = case when is_public = $3 then updated_at else clock_timestamp() end
         where id = $1 and created_by = $2 returning is_public",
    )
    .bind(id)
    .bind(owner)
    .bind(input.is_public)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(NOT_FOUND)?;
    tx.commit().await?;
    Ok(Json(json!({ "is_public": is_public })))
}

pub async fn delete(
    State(app): State<App>,
    actor: Actor,
    Path(id): Path<Uuid>,
) -> Result<Response> {
    delete_owned(&app, actor, id).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(crate) async fn delete_owned(app: &App, actor: Actor, id: Uuid) -> Result<()> {
    let owner = actor.require()?;
    let mut tx = begin_write(app, actor).await?;
    let deleted = sqlx::query("delete from archive.assignments where id = $1 and created_by = $2")
        .bind(id)
        .bind(owner)
        .execute(&mut *tx)
        .await?;
    if deleted.rows_affected() == 0 {
        return Err(NOT_FOUND);
    }
    tx.commit().await?;
    Ok(())
}
