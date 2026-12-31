use super::*;
use futures_util::TryStreamExt;
use unicode_normalization::UnicodeNormalization;

// A course is a concrete offering. Scope to exact versions used by its
// visible current papers and assignments, not all versions of those questions.
macro_rules! course_revisions {
    () => {
        concat!(
            "select d.dependency_revision_id as id
             from archive.revisions r
             join archive.objects o on o.current_revision_id=r.id and o.kind='papers'
             join archive.dependencies d on d.revision_id=r.id
             where r.course_id=$4 and d.dependency_revision_id is not null
               and ",
            records::visible_predicate!(),
            " and ",
            records::dependencies_visible!("select o.id,r.id"),
            " union
             select i.question_revision_id from archive.assignment_items i
             join archive.assignments a on a.id=i.assignment_id
             where a.course_id=$4 and (a.is_public or a.created_by=$1)"
        )
    };
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Query {
    key: String,
    /// Supply just a stem for textual candidates, or a complete compact question for structural matches.
    stem: Option<String>,
    question: Option<documents::Question>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Projection {
    MatchesOnly,
    All,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Similar {
    #[schemars(length(min = 1, max = 50))]
    questions: Vec<Query>,
    course_id: Option<Uuid>,
    #[schemars(range(min = 1, max = 10))]
    limit_per_question: Option<usize>,
    r#return: Option<Projection>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
enum Match {
    Similar,
    TextExact,
    Exact,
}

#[derive(Serialize)]
struct Candidate {
    revision_id: Uuid,
    r#match: Match,
    stem: String,
    appearances: i64,
}

pub(super) async fn similar(app: &App, actor: Actor, input: Similar) -> ToolResult {
    bounded(input.questions.len(), 50)?;
    let limit = input.limit_per_question.unwrap_or(3);
    bounded(limit, 10)?;
    let mut stems = Vec::new();
    let mut shapes = Vec::new();
    let mut keys = HashSet::new();
    for query in &input.questions {
        require(
            !query.key.trim().is_empty() && query.key.len() <= 100 && keys.insert(&query.key),
            "Question keys must be nonempty and unique (at most 100 bytes)",
        )?;
        let (stem, shape) = match (&query.stem, &query.question) {
            (Some(stem), None) if !stem.trim().is_empty() => (stem.clone(), None),
            (None, Some(question)) => {
                let root = question.build(0)?;
                root.validate()?;
                let value = json!(root);
                let stem = value.pointer("/content/data/stem").and_then(Value::as_str);
                (
                    stem.unwrap_or_default().to_owned(),
                    Some(documents::signature(value)),
                )
            }
            _ => {
                return Err(
                    "Each question requires either a nonblank stem or a complete question".into(),
                );
            }
        };
        require(
            stem.chars().count() <= 4000,
            "Search stems may contain at most 4000 characters",
        )?;
        stems.push(stem);
        shapes.push(shape);
    }
    let mut tx = archive::read_transaction(app).await?;
    if let Some(course) = input.course_id {
        courses::read(&mut tx, course).await?;
    }
    let mut matches: Vec<Vec<Candidate>> = (0..stems.len()).map(|_| Vec::new()).collect();
    {
        // Bigram overlap works on CJK and mathematical text without stemming,
        // extensions, or a model. Keep the threshold conservative; never treat
        // normalized text equality by itself as a structural match.
        let mut rows = sqlx::query_as::<_, (i64, Uuid, String, Option<Value>, bool)>(concat!(
            "with course_refs as (", course_revisions!(), "),
             probes as materialized (
                 select stem, has_shape, ordinal, lower(regexp_replace(stem, '[[:space:]]+', '', 'g')) as normalized
                 from unnest($5::text[],$6::bool[]) with ordinality q(stem,has_shape,ordinal)
             ), probe_grams as materialized (
                 select *, array(select distinct substr(normalized,i,2)
                                 from generate_series(1,length(normalized)-1) i) as grams
                 from probes
             ), stems as materialized (
                 select r.id, r.created_at,
                        coalesce(r.content#>>'{content,data,stem}','') as stem,
                        lower(regexp_replace(left(coalesce(r.content#>>'{content,data,stem}',''),4000),
                                             '[[:space:]]+', '', 'g')) as normalized
                 from archive.revisions r join archive.objects o on o.id=r.object_id
                 where o.kind='questions' and ($4::uuid is null or r.id in (select id from course_refs))
                   and ", records::visible_predicate!(), " and ",
                   records::dependencies_visible!("select o.id,r.id"),
            "), candidate_grams as materialized (
                 select *, array(select distinct substr(normalized,i,2)
                                 from generate_series(1,length(normalized)-1) i) as grams
                 from stems
             ), ranked as (
                 select q.ordinal, c.id, c.created_at, c.stem, q.stem=c.stem as same_stem,
                        q.has_shape and q.stem=c.stem as compare_shape,
                        case when q.stem=c.stem or (q.normalized=c.normalized and length(c.stem)<=4000)
                          then 1.0
                          else 2.0 * (select count(*) from unnest(q.grams) g where g=any(c.grams))
                              / nullif(cardinality(q.grams)+cardinality(c.grams),0) end as score
                 from probe_grams q join candidate_grams c on
                      q.stem=c.stem or (q.normalized<>'' and
                          (q.normalized=c.normalized or q.grams && c.grams))
             ), limited as (
                 select *, row_number() over (
                     partition by ordinal,compare_shape order by same_stem desc,score desc,created_at desc,id
                 ) as position
                 from ranked where score>=0.45
             )
             select l.ordinal,l.id,left(l.stem,240),r.content,l.same_stem
             from limited l left join archive.revisions r on l.compare_shape and r.id=l.id
             where l.compare_shape or l.position<=$7
             order by l.same_stem desc,l.score desc,l.created_at desc,l.id"
        ))
        .bind(actor.id)
        .bind(actor.admin)
        .bind(actor.reviewer)
        .bind(input.course_id)
        .bind(&stems)
        .bind(shapes.iter().map(Option::is_some).collect::<Vec<_>>())
        .bind(limit as i64)
        .fetch(&mut *tx);
        while let Some((ordinal, id, stem, content, same_stem)) = rows.try_next().await? {
            let index = ordinal as usize - 1;
            let exact = if let Some((content, shape)) = content.zip(shapes[index].as_ref()) {
                let root: QuestionNode = records::parse(content)?;
                documents::signature(json!(root)) == *shape
            } else {
                false
            };
            // Reused text without the rest of the question is not proof of identity.
            let strength = if exact {
                Match::Exact
            } else if stems[index].is_empty() {
                continue;
            } else if same_stem {
                Match::TextExact
            } else {
                Match::Similar
            };
            let candidates = &mut matches[index];
            let position = candidates.partition_point(|candidate| candidate.r#match >= strength);
            if position < limit {
                candidates.insert(
                    position,
                    Candidate {
                        revision_id: id,
                        r#match: strength,
                        stem,
                        appearances: 0,
                    },
                );
                candidates.truncate(limit);
            }
        }
    }
    let ids: Vec<_> = matches
        .iter()
        .flatten()
        .map(|candidate| candidate.revision_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let counts = appearances(&mut tx, actor, input.course_id, &ids).await?;
    let mut matched = Vec::new();
    let mut unmatched = Vec::new();
    let return_all = matches!(input.r#return, Some(Projection::All));
    for (query, mut candidates) in input.questions.into_iter().zip(matches) {
        if candidates.is_empty() {
            unmatched.push(query.key.clone());
            if !return_all {
                continue;
            }
        }
        for candidate in &mut candidates {
            candidate.appearances = counts
                .get(&candidate.revision_id)
                .copied()
                .unwrap_or_default();
        }
        matched.push(json!({"key":query.key,"candidates":candidates}));
    }
    Ok(json!({"matches":matched,"unmatched":unmatched}))
}

async fn appearances(
    db: &mut PgConnection,
    actor: Actor,
    course: Option<Uuid>,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, i64>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(Uuid, i64)> = sqlx::query_as(concat!(
        "select id,count(*) from (
             select d.dependency_revision_id as id
             from archive.revisions question
             join archive.dependencies d on d.dependency_id=question.object_id and d.dependency_revision_id=question.id
             join archive.revisions r on r.id=d.revision_id
             join archive.objects o on o.current_revision_id=r.id and o.kind='papers'
             cross join lateral jsonb_array_elements(r.content->'items') item
             where question.id=any($5)
               and item->>'question_revision_id'=d.dependency_revision_id::text
               and ($4::uuid is null or r.course_id=$4)
               and ", records::visible_predicate!(), " and ",
               records::dependencies_visible!("select o.id,r.id"),
        " union all
             select i.question_revision_id from archive.assignment_items i
             join archive.assignments a on a.id=i.assignment_id
             where i.question_revision_id=any($5) and (a.is_public or a.created_by=$1)
               and ($4::uuid is null or a.course_id=$4)
         ) occurrences group by id"
    )).bind(actor.id).bind(actor.admin).bind(actor.reviewer).bind(course).bind(ids)
        .fetch_all(db).await?;
    Ok(rows.into_iter().collect())
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(super) enum QuestionType {
    SingleChoice,
    MultipleChoice,
    TrueFalse,
    FillBlank,
    Subjective,
    Composite,
}

pub(super) async fn sample(
    db: &mut PgConnection,
    actor: Actor,
    course: Option<Uuid>,
    tags: &[String],
    types: &[QuestionType],
    count: usize,
) -> Result<Vec<Uuid>> {
    let tags: Vec<String> = tags
        .iter()
        .map(|tag| {
            tag.nfkc()
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    require(
        tags.iter().all(|tag| !tag.is_empty()),
        "Tag names must not be blank",
    )?;
    let types: Vec<_> = types.iter().map(records::enum_text).collect();
    Ok(sqlx::query_scalar(concat!(
        "with recursive course_refs as (", course_revisions!(), "),
         nodes as (
             select r.id, o.id as object_id, r.version, r.content as node
             from archive.revisions r join archive.objects o on o.id=r.object_id
             where o.kind='questions'
               and (case when $4::uuid is null then o.current_revision_id=r.id
                         else r.id in (select id from course_refs) end)
               and ", records::visible_predicate!(), " and ",
               records::dependencies_visible!("select o.id,r.id"),
        " union all
             select n.id,n.object_id,n.version,child->'node'
             from nodes n cross join lateral jsonb_array_elements(n.node#>'{content,data,subquestions}') child
         ), matching as (
             select n.id,n.object_id,n.version from nodes n
             left join lateral jsonb_array_elements_text(n.node#>'{content,data,tag_ids}') tag(id) on true
             left join archive.objects o on o.kind='tags' and o.id=tag.id::uuid
               and ", records::visible_predicate!(), "
             group by n.id,n.object_id,n.version
             having bool_or(n.node#>>'{content,kind}'='ATOMIC')
                and (cardinality($5::text[])=0 or bool_or(
                    coalesce(n.node#>>'{content,data,type}',n.node#>>'{content,kind}')=any($5)))
                and array(select lower(name) from unnest($6::text[]) names(name))
                    <@ coalesce(array_agg(lower(o.data->>'name')) filter (where o.id is not null),'{}')
         )
         select id from (select distinct on (object_id) id from matching order by object_id,version desc) chosen
         order by random() limit $7"
    )).bind(actor.id).bind(actor.admin).bind(actor.reviewer).bind(course).bind(types).bind(tags)
        .bind(count as i64).fetch_all(db).await?)
}
