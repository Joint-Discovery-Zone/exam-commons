use super::*;
use axum::{
    extract::{Path, Query, State},
    http::header,
};
use chrono::NaiveDate;
use exam_commons_domain::{AccessLevel, AssetInput, ProfileInput, Role, UserStatus, require};
use records::{enum_text, parse, record, visible_predicate};
use serde::Deserialize;
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap};

macro_rules! profile_query {
    ($condition:literal) => {
        concat!(
            "select to_jsonb(profile) from (
                select id, username, display_name, avatar_id, bio, role, status, created_at, updated_at
                from archive.users where ",
            $condition,
            ") profile"
        )
    };
}

pub async fn me(State(app): State<App>, actor: Actor) -> Reply {
    read_profile(&app, actor.require()?).await
}

pub async fn user(State(app): State<App>, Path(id): Path<Uuid>) -> Reply {
    read_profile(&app, id).await
}

pub async fn user_by_username(State(app): State<App>, Path(username): Path<String>) -> Reply {
    let value = sqlx::query_scalar(profile_query!("lower(username)=$1"))
        .bind(username.to_ascii_lowercase())
        .fetch_optional(app.pool()?)
        .await?
        .ok_or(NOT_FOUND)?;
    Ok(Json(value))
}

async fn read_profile(app: &App, id: Uuid) -> Reply {
    Ok(Json(profile_for(app, id).await?))
}

pub(crate) async fn profile_for(app: &App, id: Uuid) -> Result<Value> {
    sqlx::query_scalar(profile_query!("id=$1"))
        .bind(id)
        .fetch_optional(app.pool()?)
        .await?
        .ok_or(NOT_FOUND)
}

pub async fn profile(
    State(app): State<App>,
    actor: Actor,
    Json(input): Json<ProfileInput>,
) -> Reply {
    let id = actor.require()?;
    let username = input.username.trim().to_lowercase();
    require(
        username == format!("user-{}", id.simple())
            || ((3..=32).contains(&username.len())
                && !username.starts_with("user-")
                && username
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')),
        "Use a username of 3–32 ASCII letters, digits, underscores, or hyphens",
    )?;
    let mut tx = begin_write(&app, actor).await?;
    if let Some(avatar_id) = input.avatar_id {
        let avatar = record(&mut tx, Actor::default(), "assets", avatar_id).await?;
        require(
            avatar.owner_id == Some(id)
                && avatar.data["mime_type"].as_str().is_some_and(allowed_image)
                && avatar.data["size"]
                    .as_u64()
                    .is_some_and(|size| size <= 5 * 1024 * 1024),
            "Avatar must be your own public image upload (up to 5 MiB)",
        )?;
    }
    sqlx::query("update archive.users set username=$1,display_name=$2,avatar_id=$3,bio=$4,updated_at=now() where id=$5")
        .bind(username).bind(input.display_name).bind(input.avatar_id).bind(input.bio).bind(id).execute(&mut *tx).await?;
    let user = sqlx::query_scalar(profile_query!("id=$1"))
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(user))
}

#[derive(Deserialize)]
pub struct Moderation {
    role: Role,
    status: UserStatus,
}

pub async fn moderate(
    State(app): State<App>,
    actor: Actor,
    Path(id): Path<Uuid>,
    Json(input): Json<Moderation>,
) -> Reply {
    if !actor.admin || actor.id == Some(id) {
        return Err(FORBIDDEN);
    }
    let result =
        sqlx::query("update archive.users set role=$1,status=$2,updated_at=now() where id=$3")
            .bind(enum_text(&input.role))
            .bind(enum_text(&input.status))
            .bind(id)
            .execute(app.pool()?)
            .await?;
    if result.rows_affected() == 0 {
        return Err(NOT_FOUND);
    }
    user(State(app), Path(id)).await
}

#[derive(Deserialize)]
pub struct ContributionQuery {
    timezone: Option<String>,
}

#[derive(sqlx::FromRow)]
struct ContributionEntry {
    entry_id: Uuid,
    object_id: Uuid,
    kind: String,
    is_revision: bool,
    public_day: Option<NaiveDate>,
}

pub async fn contributions(
    State(app): State<App>,
    actor: Actor,
    Path(id): Path<Uuid>,
    Query(query): Query<ContributionQuery>,
) -> Reply {
    let pool = app.pool()?;
    let timezone = query.timezone.as_deref().unwrap_or("UTC");
    let (exists, valid_timezone): (bool, bool) = sqlx::query_as(
        "select exists(select 1 from archive.users where id=$1),
                $2 = 'UTC' or exists(select 1 from pg_timezone_names where name=$2)",
    )
    .bind(id)
    .bind(timezone)
    .fetch_one(pool)
    .await?;
    if !exists {
        return Err(NOT_FOUND);
    }
    require(valid_timezone, "Unknown contribution time zone")?;

    // Keep dependency checks separate per contribution so one hidden reference
    // does not hide unrelated entries. Dates always use anonymous visibility.
    let rows = sqlx::query_as::<_, ContributionEntry>(concat!(
        "with recursive authored as (
            select id, object_id, version, created_at
            from archive.revisions where created_by=$4
        ), candidates(entry_id, object_id, revision_id, kind, is_revision, created_at) as (
            select o.id, o.id, o.current_revision_id, o.kind, false, o.created_at
            from archive.objects o where o.owner_id=$4
                and o.kind in ('questions', 'papers', 'solutions', 'sources', 'reviews')
            union all
            select o.id, o.id, o.current_revision_id, o.kind, false, o.created_at
            from authored r join archive.objects o on o.id=r.object_id where r.version=1
            union all
            select r.id, r.object_id, r.id, o.kind, true, r.created_at
            from authored r join archive.objects o on o.id=r.object_id
        ), refs(entry_id, is_revision, id, revision) as (
            select entry_id, is_revision, object_id, revision_id from candidates
            union
            select refs.entry_id, refs.is_revision, d.dependency_id, d.dependency_revision_id
            from refs join archive.dependencies d on d.object_id=refs.id or d.revision_id=refs.revision
        ), visibility as (
            select entry_id, is_revision, bool_and(coalesce(", visible_predicate!(),
            ", false)) as visible, bool_and(coalesce(",
            visible_predicate!("null::uuid", "false", "false"),
            ", false)) as public
            from refs join archive.objects o using (id)
            group by entry_id, is_revision
        )
        select entry_id, object_id, kind, is_revision,
            case when public and (is_revision or kind='sources')
                 then (created_at at time zone $5)::date end as public_day
        from candidates join visibility using (entry_id, is_revision)
        where visible",
    ))
    .bind(actor.id)
    .bind(actor.admin)
    .bind(actor.reviewer)
    .bind(id)
    .bind(timezone)
    .fetch_all(pool)
    .await?;

    let mut counts = HashMap::from([
        ("created_question_count", 0),
        ("created_paper_count", 0),
        ("created_solution_count", 0),
        ("source_count", 0),
        ("revision_count", 0),
        ("review_count", 0),
    ]);
    let mut entries = Vec::new();
    let mut history = Vec::new();
    let mut public_days = BTreeMap::new();
    for row in rows {
        if let Some(day) = row.public_day {
            *public_days.entry(day).or_insert(0) += 1;
        }
        if row.is_revision {
            *counts.entry("revision_count").or_default() += 1;
            history.push(json!({"id":row.entry_id,"object_id":row.object_id,"kind":row.kind}));
            continue;
        }
        let key = match row.kind.as_str() {
            "questions" => "created_question_count",
            "papers" => "created_paper_count",
            "solutions" => "created_solution_count",
            "sources" => "source_count",
            "reviews" => "review_count",
            _ => continue,
        };
        *counts.entry(key).or_default() += 1;
        entries.push(json!({"id":row.entry_id,"kind":row.kind}));
    }
    Ok(Json(
        json!({"counts":counts,"objects":entries,"revisions":history,"public_days":public_days}),
    ))
}

const STORAGE_UNAVAILABLE: ApiError =
    ApiError(StatusCode::SERVICE_UNAVAILABLE, "Storage is not configured");
const STORAGE_ERROR: ApiError = ApiError(StatusCode::BAD_GATEWAY, "Storage request failed");

pub async fn upload(State(app): State<App>, actor: Actor) -> Reply {
    Ok(Json(request_upload(&app, actor).await?))
}

pub(crate) async fn request_upload(app: &App, actor: Actor) -> Result<Value> {
    let id = Uuid::new_v4();
    let owner = actor.require()?;
    let storage = app.supabase.as_ref().ok_or(STORAGE_UNAVAILABLE)?;
    let signed_url = storage.upload_url(id).await.map_err(|_| STORAGE_ERROR)?;
    let mut tx = begin_write(app, actor).await?;
    sqlx::query("insert into archive.uploads (id,owner_id) values ($1,$2)")
        .bind(id)
        .bind(owner)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(json!({"upload_id":id,"signed_url":signed_url}))
}

#[derive(Deserialize)]
pub struct CompleteUpload {
    pub upload_id: Uuid,
    pub share_authorized: bool,
    #[serde(flatten)]
    pub asset: AssetInput,
}

pub async fn confirm_upload(
    app: &App,
    db: &mut PgConnection,
    actor: Actor,
    value: Value,
) -> Result<(AssetInput, Uuid)> {
    let input: CompleteUpload = parse(value)?;
    let user = actor.require()?;
    let asset = input.asset;
    require(
        asset.size > 0 && asset.size <= 50 * 1024 * 1024 && !asset.filename.trim().is_empty(),
        "Invalid file size or name",
    )?;
    require(allowed_mime(&asset.mime_type), "Unsupported file type")?;
    require(
        asset.sha256.len() == 64 && asset.sha256.bytes().all(|c| c.is_ascii_hexdigit()),
        "Invalid SHA-256",
    )?;
    require(
        asset.access_level == AccessLevel::Private || input.share_authorized,
        "Sharing requires authorization",
    )?;
    let upload: Option<Uuid> =
        sqlx::query_scalar("delete from archive.uploads where id=$1 and owner_id=$2 returning id")
            .bind(input.upload_id)
            .bind(user)
            .fetch_optional(&mut *db)
            .await?;
    let id = upload.ok_or(NOT_FOUND)?;
    app.supabase.as_ref().ok_or(STORAGE_UNAVAILABLE)?;
    let metadata: Option<Value> = sqlx::query_scalar(
        "select metadata from storage.objects where bucket_id='exam-commons' and name=$1",
    )
    .bind(id.to_string())
    .fetch_optional(&mut *db)
    .await?;
    let metadata = metadata.ok_or("Upload has not completed")?;
    require(
        metadata["size"].as_u64() == Some(asset.size)
            && metadata["mimetype"].as_str() == Some(&asset.mime_type),
        "Uploaded file metadata differs from the request",
    )?;
    Ok((asset, id))
}

fn allowed_mime(mime: &str) -> bool {
    allowed_image(mime)
        || matches!(
            mime,
            "application/pdf"
                | "application/msword"
                | "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        )
}

fn allowed_image(mime: &str) -> bool {
    matches!(
        mime,
        "image/jpeg" | "image/png" | "image/gif" | "image/webp"
    )
}

pub fn external_url(value: &str) -> Result<String> {
    let url = url::Url::parse(value).map_err(|_| "Invalid external resource URL")?;
    require(
        matches!(url.scheme(), "http" | "https")
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none(),
        "External resource links must use HTTP or HTTPS and contain no credentials",
    )?;
    Ok(url.into())
}

#[derive(Deserialize)]
pub struct FileQuery {
    #[serde(default)]
    url: bool,
}

pub async fn file(
    State(app): State<App>,
    actor: Actor,
    Path(id): Path<Uuid>,
    Query(query): Query<FileQuery>,
) -> Result<Response> {
    let mut db = app.pool()?.acquire().await?;
    let asset = record(&mut db, actor, "assets", id).await?;
    let url = if let Some(url) = asset.data["url"].as_str() {
        external_url(url)?
    } else {
        let key: Uuid = parse(asset.data["storage_key"].clone())?;
        drop(db);
        app.supabase
            .as_ref()
            .ok_or(STORAGE_UNAVAILABLE)?
            .download_url(key)
            .await
            .map_err(|_| STORAGE_ERROR)?
    };
    let response = if query.url {
        Json(json!({"signed_url":url})).into_response()
    } else {
        (StatusCode::TEMPORARY_REDIRECT, [(header::LOCATION, url)]).into_response()
    };
    Ok(response)
}
