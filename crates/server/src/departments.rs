use super::*;
use axum::extract::{Path, Query, State};
use exam_commons_domain::{DepartmentInput, require};
use serde::Deserialize;
use sqlx::PgConnection;

#[derive(Deserialize)]
pub struct Filters {
    q: Option<String>,
    institution_id: Option<Uuid>,
    limit: Option<i64>,
    offset: Option<i64>,
}

pub async fn list(State(app): State<App>, Query(filters): Query<Filters>) -> Reply {
    let limit = filters.limit.unwrap_or(30).clamp(1, 100);
    let offset = filters.offset.unwrap_or(0).max(0);
    let mut items: Vec<Value> = sqlx::query_scalar(
        "select to_jsonb(d) from archive.departments d
         where ($1::text is null or strpos(lower(d.name), lower($1)) > 0)
           and ($2::uuid is null or d.institution_id=$2)
         order by d.name, d.id limit $3 offset $4",
    )
    .bind(filters.q)
    .bind(filters.institution_id)
    .bind(limit + 1)
    .bind(offset)
    .fetch_all(app.pool()?)
    .await?;
    let next_offset = (items.len() > limit as usize).then(|| offset + limit);
    items.truncate(limit as usize);
    Ok(Json(json!({"items":items,"next_offset":next_offset})))
}

pub async fn read(db: &mut PgConnection, id: Uuid) -> Result<Value> {
    sqlx::query_scalar("select to_jsonb(d) from archive.departments d where d.id=$1")
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(NOT_FOUND)
}

pub async fn get(State(app): State<App>, Path(id): Path<Uuid>) -> Reply {
    Ok(Json(read(&mut *app.pool()?.acquire().await?, id).await?))
}

fn editable_name(actor: Actor, input: &DepartmentInput) -> Result<&str> {
    actor.require()?;
    if !actor.admin {
        return Err(FORBIDDEN);
    }
    let name = input.name.trim();
    require(!name.is_empty(), "Department name is required")?;
    Ok(name)
}

pub async fn create(
    State(app): State<App>,
    actor: Actor,
    Json(input): Json<DepartmentInput>,
) -> Result<(StatusCode, Json<Value>)> {
    let name = editable_name(actor, &input)?;
    let mut tx = begin_write(&app, actor).await?;
    institutions::read(&mut tx, input.institution_id).await?;
    let department = sqlx::query_scalar(
        "insert into archive.departments as d (name,institution_id) values ($1,$2)
         returning to_jsonb(d)",
    )
    .bind(name)
    .bind(input.institution_id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(department)))
}

pub async fn update(
    State(app): State<App>,
    actor: Actor,
    Path(id): Path<Uuid>,
    Json(input): Json<DepartmentInput>,
) -> Reply {
    let name = editable_name(actor, &input)?;
    let mut tx = begin_write(&app, actor).await?;
    institutions::read(&mut tx, input.institution_id).await?;
    let department = sqlx::query_scalar(
        "update archive.departments d set name=$1,institution_id=$2,updated_at=now()
         where d.id=$3 returning to_jsonb(d)",
    )
    .bind(name)
    .bind(input.institution_id)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(NOT_FOUND)?;
    tx.commit().await?;
    Ok(Json(department))
}
