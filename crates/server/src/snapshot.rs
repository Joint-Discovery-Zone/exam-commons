//! One-way refresh for the local development binary only.
use futures_util::TryStreamExt;
use sqlx::{
    Connection, Executor, PgConnection,
    postgres::{PgConnectOptions, PgSslMode},
};
use std::{env, error::Error};
use url::Url;

const INIT: &str = include_str!("../../../supabase/migrations/20261227063613_init.sql");

// Parents before children. The two cyclic references are checked at commit.
// MCP plans and idempotency results are recreated empty, not copied from remote.
const TABLES: &[&str] = &[
    "users",
    "institutions",
    "departments",
    "courses",
    "course_follows",
    "objects",
    "revisions",
    "targets",
    "dependencies",
    "revision_sources",
    "paper_progress",
    "uploads",
    "self_tests",
    "self_test_items",
    "assignments",
    "assignment_items",
    "assignment_sources",
];

fn loopback(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1" | "[::1]")
}

fn local_destination() -> Result<PgConnectOptions, Box<dyn Error>> {
    // SQLx also applies PGHOSTADDR to the remote source URL.
    if env::var_os("PGHOSTADDR").is_some() {
        return Err("Snapshot mode requires PGHOSTADDR to be unset".into());
    }
    if let Ok(api) = env::var("SUPABASE_URL")
        && !api.is_empty()
        && !Url::parse(&api)?.host_str().is_some_and(loopback)
    {
        return Err("Snapshot mode requires local Supabase Auth and Storage".into());
    }
    Ok(exam_commons_server::local_database_options())
}

pub async fn download(source: &str) -> Result<(), Box<dyn Error>> {
    let destination = local_destination()?;
    let mut origin = source.parse::<PgConnectOptions>()?;
    if loopback(origin.get_host()) {
        if origin.get_port() == destination.get_port()
            && origin.get_database() == destination.get_database()
        {
            return Err("Snapshot source and destination must differ".into());
        }
    } else if !matches!(
        origin.get_ssl_mode(),
        PgSslMode::VerifyCa | PgSslMode::VerifyFull
    ) {
        origin = origin.ssl_mode(PgSslMode::Require);
    }

    println!("Downloading Exam Commons archive into local Supabase…");
    let mut remote = PgConnection::connect_with(&origin).await?;
    let mut read = remote
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await?;
    // Fail rather than silently copying a subset when the source role is subject to RLS.
    read.execute("SET LOCAL row_security = off").await?;

    let mut local = PgConnection::connect_with(&destination).await?;
    let mut write = local.begin().await?;
    write.execute("SET LOCAL lock_timeout = '5s'").await?;
    write
        .execute("DROP SCHEMA IF EXISTS archive CASCADE")
        .await?;
    sqlx::raw_sql(INIT).execute(&mut *write).await?;
    write.execute("SET CONSTRAINTS ALL DEFERRED").await?;

    let mut total = 0;
    for table in TABLES {
        // Explicit local columns also handle differences in physical column order.
        let columns: String = sqlx::query_scalar(
            "SELECT string_agg(quote_ident(column_name), ',' ORDER BY ordinal_position)
             FROM information_schema.columns WHERE table_schema='archive' AND table_name=$1",
        )
        .bind(table)
        .fetch_one(&mut *write)
        .await?;
        let copy = format!("COPY archive.{table} ({columns})");
        let mut rows = read.copy_out_raw(&format!("{copy} TO STDOUT")).await?;
        let mut sink = write.copy_in_raw(&format!("{copy} FROM STDIN")).await?;
        while let Some(row) = rows.try_next().await? {
            sink.send(row).await?;
        }
        total += sink.finish().await?;
    }
    read.rollback().await?;
    write.commit().await?;
    println!("Local archive refreshed: {total} rows.");
    Ok(())
}
