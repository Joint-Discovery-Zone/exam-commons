use super::*;
use axum::extract::{Path, State};
use serde::Deserialize;
use utoipa::ToSchema;

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ProgressInput {
    viewed: bool,
}

pub async fn progress(State(app): State<App>, actor: Actor, Path(paper): Path<Uuid>) -> Reply {
    let user = actor.require()?;
    let mut db = app.pool()?.acquire().await?;
    records::record(&mut db, actor, "papers", paper).await?;
    let viewed: Option<bool> = sqlx::query_scalar(
        "select viewed from archive.paper_progress where user_id=$1 and paper_id=$2",
    )
    .bind(user)
    .bind(paper)
    .fetch_optional(&mut *db)
    .await?;
    Ok(Json(json!({"viewed":viewed.unwrap_or(false)})))
}

pub async fn visit(State(app): State<App>, actor: Actor, Path(paper): Path<Uuid>) -> Reply {
    write_viewed(&app, actor, paper, true).await
}

pub async fn set_progress(
    State(app): State<App>,
    actor: Actor,
    Path(paper): Path<Uuid>,
    Json(input): Json<ProgressInput>,
) -> Reply {
    write_viewed(&app, actor, paper, input.viewed).await
}

async fn write_viewed(app: &App, actor: Actor, paper: Uuid, viewed: bool) -> Reply {
    let user = actor.require()?;
    let mut tx = begin_write(app, actor).await?;
    records::record(&mut tx, actor, "papers", paper).await?;
    sqlx::query(
        "insert into archive.paper_progress (user_id,paper_id,viewed) values ($1,$2,$3)
         on conflict (user_id,paper_id) do update set viewed=excluded.viewed",
    )
    .bind(user)
    .bind(paper)
    .bind(viewed)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"viewed":viewed})))
}
