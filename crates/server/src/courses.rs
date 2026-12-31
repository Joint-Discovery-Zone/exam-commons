use super::*;
use axum::extract::{Path, Query, State};
use exam_commons_domain::{CourseInput, CourseTerm, require};
use serde::Deserialize;
use sqlx::PgConnection;

#[derive(Deserialize)]
pub struct Filters {
    q: Option<String>,
    institution_id: Option<Uuid>,
    department_id: Option<Uuid>,
    year: Option<i32>,
    term: Option<CourseTerm>,
    limit: Option<i64>,
    offset: Option<i64>,
}

macro_rules! course_query {
    ($clause:literal) => {
        concat!(
            "select to_jsonb(c) || jsonb_build_object(
                'department_name', d.name, 'institution_id', i.id, 'institution_name', i.name)
             from archive.courses c
             join archive.departments d on d.id=c.department_id
             join archive.institutions i on i.id=d.institution_id ",
            $clause
        )
    };
}

pub async fn list(State(app): State<App>, Query(filters): Query<Filters>) -> Reply {
    validate_year(filters.year)?;
    let limit = filters.limit.unwrap_or(30).clamp(1, 100);
    let offset = filters.offset.unwrap_or(0).max(0);
    let mut items: Vec<Value> = sqlx::query_scalar(course_query!(
        "where ($1::text is null or strpos(lower(c.name), lower($1)) > 0
            or strpos(lower(d.name), lower($1)) > 0
            or strpos(lower(i.name), lower($1)) > 0
            or strpos(lower(c.code), lower($1)) > 0)
            and ($2::uuid is null or i.id=$2)
            and ($3::uuid is null or c.department_id=$3)
            and ($6::integer is null or c.year=$6)
            and ($7::text is null or c.term=$7)
         order by i.name, c.name, c.year desc nulls last, c.term, c.id limit $4 offset $5"
    ))
    .bind(filters.q)
    .bind(filters.institution_id)
    .bind(filters.department_id)
    .bind(limit + 1)
    .bind(offset)
    .bind(filters.year)
    .bind(filters.term.as_ref().map(records::enum_text))
    .fetch_all(app.pool()?)
    .await?;
    let next_offset = (items.len() > limit as usize).then(|| offset + limit);
    items.truncate(limit as usize);
    Ok(Json(json!({"items":items,"next_offset":next_offset})))
}

pub async fn read(db: &mut PgConnection, id: Uuid) -> Result<Value> {
    sqlx::query_scalar(course_query!("where c.id=$1"))
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or(NOT_FOUND)
}

pub async fn get(State(app): State<App>, Path(id): Path<Uuid>) -> Reply {
    Ok(Json(read(&mut *app.pool()?.acquire().await?, id).await?))
}

pub fn validate_periods(periods: Option<&str>) -> Result<()> {
    if let Some(periods) = periods {
        for period in periods.split(',') {
            let (year, term) = period.split_once('-').ok_or("Invalid periods")?;
            require(
                year.len() == 4
                    && year
                        .parse::<i32>()
                        .is_ok_and(|y| (1000..=9999).contains(&y))
                    && matches!(term, "Spring" | "Fall"),
                "Invalid periods",
            )?;
        }
    }
    Ok(())
}

pub fn validate_year(year: Option<i32>) -> Result<()> {
    require(
        year.is_none_or(|value| (1000..=9999).contains(&value)),
        "Course year must have four digits",
    )?;
    Ok(())
}

fn clean(input: CourseInput) -> Result<CourseInput> {
    validate_year(input.year)?;
    let name = input.name.trim().to_owned();
    let code = input.code.map(|code| code.trim().to_owned());
    require(!name.is_empty(), "Course name is required")?;
    require(code.as_deref() != Some(""), "Course code must not be empty")?;
    Ok(CourseInput {
        name,
        code,
        ..input
    })
}

pub async fn create(
    State(app): State<App>,
    actor: Actor,
    Json(input): Json<CourseInput>,
) -> Result<(StatusCode, Json<Value>)> {
    let mut tx = begin_write(&app, actor).await?;
    let input = clean(input)?;
    departments::read(&mut tx, input.department_id).await?;
    let id = sqlx::query_scalar(
        "insert into archive.courses (name,department_id,code,year,term) values ($1,$2,$3,$4,$5) returning id",
    )
    .bind(input.name)
    .bind(input.department_id)
    .bind(input.code)
    .bind(input.year)
    .bind(input.term.as_ref().map(records::enum_text))
    .fetch_one(&mut *tx)
    .await?;
    let course = read(&mut tx, id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(course)))
}

pub async fn update(
    State(app): State<App>,
    actor: Actor,
    Path(id): Path<Uuid>,
    Json(input): Json<CourseInput>,
) -> Reply {
    actor.require()?;
    if !actor.admin {
        return Err(FORBIDDEN);
    }
    let mut tx = begin_write(&app, actor).await?;
    let input = clean(input)?;
    departments::read(&mut tx, input.department_id).await?;
    let id = sqlx::query_scalar(
        "update archive.courses set name=$1,department_id=$2,code=$3,year=$4,term=$5,updated_at=now()
         where id=$6 returning id",
    )
    .bind(input.name)
    .bind(input.department_id)
    .bind(input.code)
    .bind(input.year)
    .bind(input.term.as_ref().map(records::enum_text))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(NOT_FOUND)?;
    let course = read(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(course))
}

pub async fn followed(State(app): State<App>, actor: Actor) -> Reply {
    let user = actor.require()?;
    let items: Vec<Value> = sqlx::query_scalar(course_query!(
        "join archive.course_follows f on f.course_id=c.id
         where f.user_id=$1 order by f.created_at desc, f.course_id"
    ))
    .bind(user)
    .fetch_all(app.pool()?)
    .await?;
    Ok(Json(json!({"items":items})))
}

pub async fn follow(State(app): State<App>, actor: Actor, Path(course): Path<Uuid>) -> Reply {
    let user = actor.require()?;
    let mut tx = begin_write(&app, actor).await?;
    read(&mut tx, course).await?;
    sqlx::query(
        "insert into archive.course_follows (user_id,course_id) values ($1,$2) on conflict do nothing",
    )
    .bind(user)
    .bind(course)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(json!({"course_id":course,"followed":true})))
}

pub async fn unfollow(State(app): State<App>, actor: Actor, Path(course): Path<Uuid>) -> Reply {
    let user = actor.require()?;
    let mut tx = begin_write(&app, actor).await?;
    sqlx::query("delete from archive.course_follows where user_id=$1 and course_id=$2")
        .bind(user)
        .bind(course)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(json!({"course_id":course,"followed":false})))
}
