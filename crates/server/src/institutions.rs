use super::*;
use axum::extract::{Path, Query, State};
use exam_commons_domain::{InstitutionInput, require};
use serde::Deserialize;
use sqlx::PgConnection;

#[derive(Deserialize)]
pub struct Filters {
    q: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
}

pub async fn list(State(app): State<App>, Query(filters): Query<Filters>) -> Reply {
    let limit = filters.limit.unwrap_or(30).clamp(1, 100);
    let offset = filters.offset.unwrap_or(0).max(0);
    let mut items: Vec<Value> = sqlx::query_scalar(
        "select to_jsonb(i) from archive.institutions i
         where $1::text is null or strpos(lower(i.name), lower($1)) > 0
         order by i.name, i.id limit $2 offset $3",
    )
    .bind(filters.q)
    .bind(limit + 1)
    .bind(offset)
    .fetch_all(app.pool()?)
    .await?;
    let next_offset = (items.len() > limit as usize).then(|| offset + limit);
    items.truncate(limit as usize);
    Ok(Json(json!({"items":items,"next_offset":next_offset})))
}

pub async fn read(db: &mut PgConnection, id: Uuid) -> Result<Value> {
    sqlx::query_scalar("select to_jsonb(i) from archive.institutions i where i.id=$1")
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(NOT_FOUND)
}

pub async fn get(State(app): State<App>, Path(id): Path<Uuid>) -> Reply {
    Ok(Json(read(&mut *app.pool()?.acquire().await?, id).await?))
}

fn editable_name(actor: Actor, input: &InstitutionInput) -> Result<&str> {
    actor.require()?;
    if !actor.admin {
        return Err(FORBIDDEN);
    }
    let name = input.name.trim();
    require(!name.is_empty(), "Institution name is required")?;
    Ok(name)
}

pub async fn create(
    State(app): State<App>,
    actor: Actor,
    Json(input): Json<InstitutionInput>,
) -> Result<(StatusCode, Json<Value>)> {
    let name = editable_name(actor, &input)?;
    let mut tx = begin_write(&app, actor).await?;
    let institution = sqlx::query_scalar(
        "insert into archive.institutions as i (name) values ($1) returning to_jsonb(i)",
    )
    .bind(name)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(institution)))
}

pub async fn update(
    State(app): State<App>,
    actor: Actor,
    Path(id): Path<Uuid>,
    Json(input): Json<InstitutionInput>,
) -> Reply {
    let name = editable_name(actor, &input)?;
    let mut tx = begin_write(&app, actor).await?;
    let institution = sqlx::query_scalar(
        "update archive.institutions i set name=$1,updated_at=now()
         where i.id=$2 returning to_jsonb(i)",
    )
    .bind(name)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(NOT_FOUND)?;
    tx.commit().await?;
    Ok(Json(institution))
}
