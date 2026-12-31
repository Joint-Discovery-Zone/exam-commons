mod accounts;
mod activity;
mod assignments;
mod contract;
mod courses;
mod departments;
mod institutions;
mod mcp;
mod records;
mod self_tests;
mod versions;

use std::{
    net::{Ipv4Addr, SocketAddr},
    time::Duration,
};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, FromRequestParts},
    http::{StatusCode, request::Parts},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use exam_commons_infrastructure::Supabase;
use serde_json::{Value, json};
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions, PgSslMode},
};
use uuid::Uuid;

pub use contract::document as openapi_document;
pub use mcp::check_tool_schemas;

// Use the documented Vercel Functions request body limit of 4.5 MB for Rust.
const MAX_REQUEST_BODY_BYTES: usize = 4_500_000;

#[derive(Clone)]
struct App {
    db: Option<PgPool>,
    supabase: Option<Supabase>,
}

impl App {
    fn pool(&self) -> Result<&PgPool> {
        self.db.as_ref().ok_or(ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "Database is not configured",
        ))
    }
}

pub fn router(local_addr: SocketAddr) -> Router {
    dotenvy::dotenv().ok();
    router_with_pool(
        PgPoolOptions::new().max_connections(5),
        Some(local_database_options()),
        Supabase::from_env(Some("http://127.0.0.1:54321")),
        Some(format!("http://{local_addr}/mcp")),
    )
}

pub fn serverless_router() -> Router {
    dotenvy::dotenv().ok();
    // Vercel also exposes the production domain in previews.
    let mcp_resource = if std::env::var("VERCEL_ENV").as_deref() == Ok("production") {
        nonempty_env("VERCEL_PROJECT_PRODUCTION_URL").map(|domain| format!("https://{domain}/mcp"))
    } else {
        None
    };
    // A session pooler reserves a database connection for each open client,
    // including idle connections kept by warm function instances.
    router_with_pool(
        PgPoolOptions::new()
            .max_connections(1)
            .idle_timeout(Duration::from_secs(15)),
        production_database_options(),
        Supabase::from_env(None),
        mcp_resource,
    )
}

fn router_with_pool(
    pool_options: PgPoolOptions,
    database: Option<PgConnectOptions>,
    supabase: Option<Supabase>,
    mcp_resource: Option<String>,
) -> Router {
    let db =
        database.map(|options| pool_options.connect_lazy_with(options.statement_cache_capacity(0)));
    with_state(App { db, supabase }, mcp_resource.as_deref())
}

fn with_state(state: App, mcp_resource: Option<&str>) -> Router {
    Router::new()
        .merge(mcp::routes(&state, mcp_resource))
        .route(
            "/api/v1/health",
            get(|| async { Json(json!({"status":"ok"})) }),
        )
        .route("/api/v1/openapi", get(contract::openapi))
        .route(
            "/api/v1/assignments/{id}/visibility",
            put(assignments::set_visibility),
        )
        .route(
            "/api/v1/assignments/{id}/context",
            get(assignments::context),
        )
        .route(
            "/api/v1/assignments",
            get(assignments::list).post(assignments::create),
        )
        .route(
            "/api/v1/assignments/{id}",
            get(assignments::read)
                .put(assignments::update)
                .delete(assignments::delete),
        )
        .route(
            "/api/v1/papers/{id}/progress",
            get(activity::progress).put(activity::set_progress),
        )
        .route("/api/v1/papers/{id}/visit", post(activity::visit))
        .route(
            "/api/v1/self-tests",
            get(self_tests::list).post(self_tests::create),
        )
        .route(
            "/api/v1/self-tests/{id}",
            get(self_tests::read).delete(self_tests::delete),
        )
        .route(
            "/api/v1/self-tests/{id}/submission",
            put(self_tests::submit),
        )
        .route(
            "/api/v1/self-tests/{id}/answers",
            put(self_tests::save_answer),
        )
        .route("/api/v1/self-tests/{id}/marks", put(self_tests::save_mark))
        .route("/api/v1/self-tests/{id}/grading", get(self_tests::grading))
        .route(
            "/api/v1/self-tests/{id}/grades",
            put(self_tests::save_grade),
        )
        .route(
            "/api/v1/institutions",
            get(institutions::list).post(institutions::create),
        )
        .route(
            "/api/v1/institutions/{id}",
            get(institutions::get).put(institutions::update),
        )
        .route(
            "/api/v1/departments",
            get(departments::list).post(departments::create),
        )
        .route(
            "/api/v1/departments/{id}",
            get(departments::get).put(departments::update),
        )
        .route("/api/v1/courses", get(courses::list).post(courses::create))
        .route(
            "/api/v1/courses/{id}",
            get(courses::get).put(courses::update),
        )
        .route("/api/v1/users/me", get(accounts::me).put(accounts::profile))
        .route("/api/v1/users/me/followed-courses", get(courses::followed))
        .route(
            "/api/v1/users/me/followed-courses/{course_id}",
            put(courses::follow).delete(courses::unfollow),
        )
        .route("/api/v1/users/{id}", get(accounts::user))
        .route(
            "/api/v1/users/by-username/{username}",
            get(accounts::user_by_username),
        )
        .route(
            "/api/v1/users/{id}/contributions",
            get(accounts::contributions),
        )
        .route("/api/v1/users/{id}/moderation", put(accounts::moderate))
        .route("/api/v1/assets/upload", post(accounts::upload))
        .route("/api/v1/assets/{id}/file", get(accounts::file))
        .route("/api/v1/tags/{id}/statistics", get(records::tag_statistics))
        .route(
            "/api/v1/revisions/questions",
            post(versions::question_batch),
        )
        .route("/api/v1/revisions/{id}", get(versions::revision))
        .route("/api/v1/revisions/{id}/context", get(versions::context))
        .route("/api/v1/{kind}", get(records::list).post(records::create))
        .route("/api/v1/{kind}/{id}", get(records::get))
        .route(
            "/api/v1/{kind}/{id}/context",
            get(versions::auxiliary_context),
        )
        .route("/api/v1/{kind}/{id}/status", put(versions::publication))
        .route(
            "/api/v1/{kind}/{id}/revisions",
            get(versions::history).post(versions::edit),
        )
        .route(
            "/api/v1/{kind}/{id}/revisions/{revision}/restore",
            post(versions::restore),
        )
        .layer(axum::middleware::from_fn(no_cache))
        .layer(DefaultBodyLimit::max(MAX_REQUEST_BODY_BYTES))
        .with_state(state)
}

async fn no_cache(request: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("private, no-store"),
    );
    response
}

pub fn local_database_options() -> PgConnectOptions {
    PgConnectOptions::new_without_pgpass()
        .host("127.0.0.1")
        .hostaddr(Ipv4Addr::LOCALHOST)
        .port(54322)
        .username("postgres")
        .database("postgres")
        .password("postgres")
        .ssl_mode(PgSslMode::Prefer)
}

fn production_database_options() -> Option<PgConnectOptions> {
    if std::env::var("VERCEL_ENV").as_deref() != Ok("production") {
        return None;
    }

    let host = nonempty_env("POSTGRES_POOLER_HOST")?;
    let project_ref = nonempty_env("SUPABASE_PROJECT_REF")?;
    let database = nonempty_env("POSTGRES_DATABASE")?;
    let password = nonempty_env("POSTGRES_PASSWORD")?;
    // Supavisor uses a project-qualified role and port 5432 for session mode.
    Some(
        PgConnectOptions::new_without_pgpass()
            .host(&host)
            .port(5432)
            .username(&format!("postgres.{project_ref}"))
            .database(&database)
            .password(&password)
            .ssl_mode(PgSslMode::Require),
    )
}

fn nonempty_env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

type Result<T> = std::result::Result<T, ApiError>;
type Reply = Result<Json<Value>>;

#[derive(Debug)]
struct ApiError(StatusCode, &'static str);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error":self.1}))).into_response()
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        if let sqlx::Error::Database(ref db) = error
            && db.is_unique_violation()
        {
            return Self(
                StatusCode::CONFLICT,
                "A record with the same identity already exists",
            );
        }
        eprintln!("Database request failed: {error}");
        Self(StatusCode::SERVICE_UNAVAILABLE, "Database request failed")
    }
}

impl From<&'static str> for ApiError {
    fn from(message: &'static str) -> Self {
        Self(StatusCode::UNPROCESSABLE_ENTITY, message)
    }
}

const NOT_FOUND: ApiError = ApiError(StatusCode::NOT_FOUND, "Record not found");
const FORBIDDEN: ApiError = ApiError(StatusCode::FORBIDDEN, "Insufficient permissions");
const CONFLICT: ApiError = ApiError(
    StatusCode::CONFLICT,
    "Base revision changed; reload and reconcile your changes",
);
const AUTH_REQUIRED: ApiError = ApiError(
    StatusCode::UNAUTHORIZED,
    "A valid Supabase access token is required",
);

#[derive(Clone, Copy, Default)]
struct Actor {
    id: Option<Uuid>,
    reviewer: bool,
    admin: bool,
}

impl Actor {
    fn require(self) -> Result<Uuid> {
        self.id.ok_or(AUTH_REQUIRED)
    }
}

fn bearer(parts: &Parts) -> Result<Option<&str>> {
    parts
        .headers
        .get(axum::http::header::AUTHORIZATION)
        .map(|auth| {
            let (scheme, token) = auth
                .to_str()
                .ok()
                .and_then(|header| header.split_once(' '))
                .ok_or(AUTH_REQUIRED)?;
            if !scheme.eq_ignore_ascii_case("bearer") || token.is_empty() {
                return Err(AUTH_REQUIRED);
            }
            Ok(token)
        })
        .transpose()
}

fn auth_error(status: Option<StatusCode>) -> ApiError {
    if status.is_some_and(|status| status.is_client_error()) {
        AUTH_REQUIRED
    } else {
        ApiError(
            StatusCode::BAD_GATEWAY,
            "Authentication service is unavailable",
        )
    }
}

impl FromRequestParts<App> for Actor {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self> {
        let Some(token) = bearer(parts)? else {
            return Ok(Self::default());
        };
        let identity = app
            .supabase
            .as_ref()
            .ok_or(ApiError(
                StatusCode::SERVICE_UNAVAILABLE,
                "Supabase Auth is not configured",
            ))?
            .identity(token)
            .await
            .map_err(|err| auth_error(err.status()))?;
        Self::for_user(app, identity.id).await
    }
}

impl Actor {
    async fn for_user(app: &App, id: Uuid) -> Result<Self> {
        let pool = app.pool()?;
        let account_query = "select role, status from archive.users where id=$1";
        let account: Option<(String, String)> = sqlx::query_as(account_query)
            .bind(id)
            .fetch_optional(pool)
            .await?;
        let (role, status): (String, String) = match account {
            Some(account) => account,
            None => {
                sqlx::query(
                    "insert into archive.users (id, username) values ($1, $2)
                     on conflict (id) do nothing",
                )
                .bind(id)
                .bind(format!("user-{}", id.simple()))
                .execute(pool)
                .await?;
                sqlx::query_as(account_query)
                    .bind(id)
                    .fetch_one(pool)
                    .await?
            }
        };
        if status != "ACTIVE" {
            return Err(FORBIDDEN);
        }
        Ok(Self {
            id: Some(id),
            reviewer: matches!(role.as_str(), "ADMIN" | "REVIEWER"),
            admin: role == "ADMIN",
        })
    }
}

async fn begin_write(app: &App, actor: Actor) -> Result<sqlx::Transaction<'_, sqlx::Postgres>> {
    let id = actor.require()?;
    let mut tx = app.pool()?.begin().await?;
    let account: Option<(String, String)> =
        sqlx::query_as("select status,role from archive.users where id=$1 for share")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
    let (status, role) = account.ok_or(FORBIDDEN)?;
    if status != "ACTIVE"
        || (actor.reviewer && !matches!(role.as_str(), "REVIEWER" | "ADMIN"))
        || (actor.admin && role != "ADMIN")
    {
        return Err(FORBIDDEN);
    }
    Ok(tx)
}
