use super::*;

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Institution,
    Department,
    Course,
    Paper,
    Question,
    Assignment,
    Solution,
    Source,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Institution => "institution",
            Self::Department => "department",
            Self::Course => "course",
            Self::Paper => "paper",
            Self::Question => "question",
            Self::Assignment => "assignment",
            Self::Solution => "solution",
            Self::Source => "source",
        }
    }
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
#[schemars(inline)]
struct Filters {
    institution: Option<String>,
    institution_id: Option<Uuid>,
    department_id: Option<Uuid>,
    course_id: Option<Uuid>,
    /// Include other offerings in the same department with the same name or code.
    related_offerings: bool,
    year_from: Option<i32>,
    year_to: Option<i32>,
    term: Option<String>,
    paper_kinds: Option<Vec<String>>,
    question_revision_id: Option<Uuid>,
    /// true searches only one's own assignments; otherwise public and one's own.
    mine: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Sort {
    Relevance,
    Recent,
    Completeness,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Search {
    sort: Option<Sort>,
    kinds: Option<Vec<Kind>>,
    query: Option<String>,
    #[serde(default)]
    filters: Filters,
    #[schemars(range(min = 1, max = 50))]
    limit: Option<i64>,
    #[schemars(range(min = 0, max = 100000))]
    offset: Option<i64>,
}

pub(super) async fn search(app: &App, actor: Actor, input: Search) -> ToolResult {
    let filters = input.filters;
    courses::validate_year(filters.year_from)?;
    courses::validate_year(filters.year_to)?;
    require(
        filters
            .year_from
            .zip(filters.year_to)
            .is_none_or(|(from, to)| from <= to),
        "year_from must not exceed year_to",
    )?;
    if let Some(term) = &filters.term {
        let _: CourseTerm = records::parse(json!(term))?;
    }
    if let Some(kinds) = &filters.paper_kinds {
        let _: Vec<PaperKind> = records::parse(json!(kinds))?;
    }
    let kinds: Vec<_> = input
        .kinds
        .unwrap_or_else(|| vec![Kind::Course, Kind::Paper, Kind::Question])
        .into_iter()
        .map(Kind::name)
        .collect();
    let limit = input.limit.unwrap_or(20).clamp(1, 50);
    let offset = input.offset.unwrap_or_default();
    require(
        (0..=100000).contains(&offset),
        "offset is outside the supported range",
    )?;
    // Use the same object and dependency visibility predicates as the REST archive.
    let results: Vec<Value> = sqlx::query_scalar(concat!(
        "with candidates as (
            select 'institution' as kind,i.id,i.name,i.created_at,null::uuid as course_id,
                null::uuid as department_id,i.id as institution_id,null::text as status,
                null::uuid as revision_id,null::text as paper_kind,null::text as question_revision_id,i.name as search,null::jsonb as items
            from archive.institutions i where 'institution'=any($4)
            union all
            select 'department',d.id,d.name,d.created_at,null,d.id,d.institution_id,null,null,null,null,d.name,null
            from archive.departments d where 'department'=any($4)
            union all
            select 'course',c.id,c.name,c.created_at,c.id,c.department_id,null,null,null,null,null,concat_ws(' ',c.name,c.code),null
            from archive.courses c where 'course'=any($4)
            union all
            select 'assignment',a.id,a.name,a.updated_at,a.course_id,null,null,
                case when a.is_public then 'PUBLIC' else 'PRIVATE' end,null,null,null,a.name,null
            from archive.assignments a where 'assignment'=any($4)
                and (a.created_by=$1 or (a.is_public and not $15))
            union all
            select case o.kind when 'papers' then 'paper' when 'questions' then 'question'
                when 'solutions' then 'solution' else 'source' end,o.id,
                left(coalesce(r.content->>'name', r.content#>>'{content,data,stem}', r.content->>'title', o.data->>'name'),160),
                o.updated_at,r.course_id,null,null,o.status,r.id,
                case when o.kind='papers' then r.content->>'kind' end,
                o.data->>'question_revision_id',coalesce(r.content,o.data)::text,
                case when o.kind='papers' then r.content->'items' end
            from archive.objects o left join archive.revisions r on o.current_revision_id=r.id
            where o.kind in ('papers','questions','solutions','sources')
                and (case o.kind when 'papers' then 'paper' when 'questions' then 'question'
                    when 'solutions' then 'solution' else 'source' end)=any($4)
                and ", records::visible_predicate!(), " and ",
                records::dependencies_visible!("select o.id,o.current_revision_id"),
        ")
        select jsonb_strip_nulls(jsonb_build_object('ref', a.kind||':'||a.id,
            'name',a.name,'status',a.status,'revision_id',a.revision_id,'paper_kind',a.paper_kind,
            'course_id',c.id,'course',c.name,'year',c.year,'term',c.term,
            'department_id',d.id,'department',d.name,'institution_id',i.id,'institution',i.name,
            'question_revision_id',a.question_revision_id,
            'items',jsonb_array_length(a.items),'missing',missing.count))
        from candidates a
        left join archive.courses c on c.id=a.course_id
        left join archive.departments d on d.id=coalesce(a.department_id,c.department_id)
        left join archive.institutions i on i.id=coalesce(a.institution_id,d.institution_id)
        left join lateral (
            select count(*) filter (where item->>'question_revision_id' is null) as count
            from jsonb_array_elements(a.items) item
        ) missing on a.items is not null
        where ($5::text is null or strpos(lower(concat_ws(' ',a.search,c.name,c.code,d.name,i.name)),lower($5))>0)
          and ($6::text is null or strpos(lower(i.name),lower($6))>0)
          and ($7::uuid is null or i.id=$7)
          and ($8::uuid is null or d.id=$8)
          and ($9::uuid is null or c.id=$9 or ($16 and exists (
              select 1 from archive.courses base where base.id=$9 and c.department_id=base.department_id
                and (c.name=base.name or c.code=base.code))))
          and ($10::integer is null or c.year >= $10)
          and ($11::integer is null or c.year <= $11)
          and ($12::text is null or c.term=$12)
          and ($13::text[] is null or a.paper_kind=any($13))
          and ($14::text is null or a.question_revision_id=$14 or (a.kind='question' and a.revision_id::text=$14))
        order by case when $19='relevance' and $5 is not null and lower(a.name)=lower($5) then 0 else 1 end,
            case when $19='completeness' then 1 - missing.count::float / nullif(jsonb_array_length(a.items),0) end desc nulls last,
            a.created_at desc,a.kind,a.id limit $17 offset $18"
    )).bind(actor.id).bind(actor.admin).bind(actor.reviewer).bind(kinds)
        .bind(input.query.as_deref().map(str::trim)).bind(filters.institution)
        .bind(filters.institution_id).bind(filters.department_id).bind(filters.course_id)
        .bind(filters.year_from).bind(filters.year_to).bind(filters.term).bind(filters.paper_kinds)
        .bind(filters.question_revision_id.map(|id| id.to_string())).bind(filters.mine).bind(filters.related_offerings)
        .bind(limit+1).bind(offset).bind(match input.sort.unwrap_or(Sort::Relevance) {

            Sort::Recent => "recent", Sort::Completeness => "completeness", Sort::Relevance => "relevance",
        }).fetch_all(app.pool()?).await?;
    let next = (results.len() > limit as usize).then_some(offset + limit);
    Ok(
        json!({"results":results.into_iter().take(limit as usize).collect::<Vec<_>>(),"next_offset":next}),
    )
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum View {
    Summary,
    Study,
    Edit,
    Review,
    History,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Include {
    Questions,
    Scores,
    Solutions,
    Sources,
    Reviews,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Range {
    /// First item position (1-based inclusive).
    from: usize,
    /// Last item position (1-based inclusive).
    to: usize,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Read {
    /// Typed references such as paper:UUID, question_revision:UUID, assignment:UUID or self_test:UUID.
    refs: Vec<String>,
    view: Option<View>,
    #[serde(default)]
    include: Vec<Include>,
    items: Option<Range>,
    history_offset: Option<i64>,
}

pub(super) fn reference(input: &str) -> Result<(&str, Uuid)> {
    let (kind, id) = input
        .split_once(':')
        .ok_or("Use a typed reference such as paper:UUID")?;
    Ok((kind, id.parse().map_err(|_| "Invalid reference UUID")?))
}

pub(super) fn versioned_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "paper" | "paper_revision" => Some("papers"),
        "question" | "question_revision" => Some("questions"),
        "solution" | "solution_revision" => Some("solutions"),
        _ => None,
    }
}

pub(super) async fn revision_for(
    db: &mut PgConnection,
    actor: Actor,
    kind: &str,
    id: Uuid,
) -> Result<versions::Revision> {
    if kind == "revision" || kind.ends_with("_revision") {
        let row = versions::accessible(db, actor, id).await?;
        if kind != "revision" && versioned_kind(kind) != Some(row.kind.as_str()) {
            return Err(NOT_FOUND);
        }
        return Ok(row);
    }
    let kind = versioned_kind(kind).ok_or(NOT_FOUND)?;
    let row = records::record(db, actor, kind, id).await?;
    versions::accessible(db, actor, row.current_revision_id.ok_or(NOT_FOUND)?).await
}

pub(super) async fn read_transaction(app: &App) -> Result<sqlx::Transaction<'_, sqlx::Postgres>> {
    let mut tx = app.pool()?.begin().await?;
    sqlx::query("set transaction isolation level repeatable read read only")
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

fn slice(len: usize, range: Option<&Range>) -> std::ops::Range<usize> {
    range.map_or(0..len, |range| (range.from - 1).min(len)..range.to.min(len))
}

enum Loaded {
    Value(Value),
    Paper(versions::Revision, PaperContent),
    Assignment(Value),
    Revision(versions::Revision),
}

pub(super) async fn read(app: &App, actor: Actor, input: Read) -> ToolResult {
    bounded(input.refs.len(), 100)?;
    require(
        input
            .items
            .as_ref()
            .is_none_or(|r| r.from > 0 && r.from <= r.to),
        "Invalid inclusive item range",
    )?;
    let view = input.view.unwrap_or(View::Summary);
    let include = |field| input.include.contains(&field);
    let show_questions = include(Include::Questions) || matches!(view, View::Study | View::Edit);
    let show_scores = include(Include::Scores) || matches!(view, View::Study | View::Edit);
    let show_sources = include(Include::Sources) || view == View::Review;
    let show_reviews = include(Include::Reviews) || view == View::Review;
    let show_solutions = include(Include::Solutions);
    let mut tx = read_transaction(app).await?;
    let refs: Vec<_> = input
        .refs
        .iter()
        .map(|target| reference(target))
        .collect::<Result<_>>()?;
    let requests: HashSet<_> = refs
        .iter()
        .filter_map(|(kind, id)| {
            (*kind == "revision" || versioned_kind(kind).is_some())
                .then_some((*id, *kind == "revision" || kind.ends_with("_revision")))
        })
        .collect();
    let versions = versions::visible_revisions(&mut tx, actor, requests).await?;
    let mut entries = Vec::new();
    let mut ids = HashSet::new();
    let mut solution_ids = HashSet::new();
    let mut returned_ids = HashSet::new();
    for (target, (kind, id)) in input.refs.iter().zip(refs) {
        let entry = match kind {
            "self_test" => {
                let test = self_tests::load(&mut tx, actor.require()?, id, false).await?;
                let items = self_tests::items(&mut tx, id).await?;
                let mut value = if view == View::Summary && !show_questions && input.items.is_none()
                {
                    let summary = json!(test);
                    json!({"id":test.id,"name":summary["name"],"course_id":test.course_id,"submitted_at":test.submitted_at})
                } else {
                    let selected = &items[slice(items.len(), input.items.as_ref())];
                    let questions = self_tests::questions(&mut tx, actor, selected).await?;
                    self_tests::detail(&test, selected, &questions)
                };
                if input.items.is_some() {
                    let fields = value.as_object_mut().expect("self-test projection");
                    fields.remove("body");
                    let ids: HashSet<_> = items[slice(items.len(), input.items.as_ref())]
                        .iter()
                        .map(|item| item.id)
                        .collect();
                    for key in ["answers", "grades", "marked_item_ids"] {
                        if let Some(entries) = fields.get_mut(key).and_then(Value::as_array_mut) {
                            entries.retain(|entry| {
                                let id = entry.as_str().or_else(|| entry["item_id"].as_str());
                                id.and_then(|id| id.parse::<Uuid>().ok())
                                    .is_some_and(|id| ids.contains(&id))
                            });
                        }
                    }
                }
                value["item_count"] = json!(items.len());
                // Never attach a self-test's solution context here. The
                // post-submission grading tool resolves only frozen references.
                Loaded::Value(value)
            }
            "assignment" => {
                let value = assignments::detail(&mut tx, actor, id).await?;
                let items = value["items"]
                    .as_array()
                    .ok_or("Invalid assignment items")?;
                for item in &items[slice(items.len(), input.items.as_ref())] {
                    let id: Uuid = records::parse(item["question_revision_id"].clone())?;
                    ids.insert(id);
                    if show_questions {
                        returned_ids.insert(id);
                    }
                    if show_solutions {
                        solution_ids.insert(id);
                    }
                }
                Loaded::Assignment(value)
            }
            "course" => Loaded::Value(courses::read(&mut tx, id).await?),
            "institution" => Loaded::Value(institutions::read(&mut tx, id).await?),
            "department" => Loaded::Value(departments::read(&mut tx, id).await?),
            "source" => Loaded::Value(
                records::record(&mut tx, actor, "sources", id)
                    .await?
                    .response(),
            ),
            _ => {
                let pinned = kind == "revision" || kind.ends_with("_revision");
                let revision = versions.get(&(id, pinned)).ok_or(NOT_FOUND)?.clone();
                require(
                    kind == "revision" || versioned_kind(kind) == Some(revision.kind.as_str()),
                    "Revision does not match the reference kind",
                )?;
                if view == View::History {
                    let offset = input.history_offset.unwrap_or_default();
                    require(offset >= 0, "Invalid history offset")?;
                    Loaded::Value(
                        versions::history_page(&mut tx, actor, revision.object_id, offset).await?,
                    )
                } else if revision.kind == "papers" {
                    let paper: PaperContent = records::parse(revision.snapshot())?;
                    ids.extend(paper.items().filter_map(|item| item.question_revision_id));
                    let selected = &paper.items[slice(paper.items.len(), input.items.as_ref())];
                    if show_questions {
                        returned_ids
                            .extend(selected.iter().filter_map(|item| item.question_revision_id));
                    }
                    if show_solutions {
                        solution_ids
                            .extend(selected.iter().filter_map(|item| item.question_revision_id));
                    }
                    Loaded::Paper(revision, paper)
                } else {
                    if show_solutions && revision.kind == "questions" {
                        solution_ids.insert(revision.id);
                    }
                    Loaded::Revision(revision)
                }
            }
        };
        entries.push((target, entry));
    }
    let question_contents =
        versions::visible_question_contents(&mut tx, actor, &ids.into_iter().collect::<Vec<_>>())
            .await?;
    let questions: HashMap<Uuid, QuestionNode> = question_contents
        .iter()
        .map(|(id, value)| Ok((*id, records::parse(value.clone())?)))
        .collect::<Result<_>>()?;
    let mut results = Vec::new();
    for (target, entry) in entries {
        let value = match entry {
            Loaded::Value(value) => value,
            Loaded::Assignment(mut value) => {
                let items = value["items"]
                    .as_array_mut()
                    .ok_or("Invalid assignment items")?;
                let selected = slice(items.len(), input.items.as_ref());
                let count = items.len();
                let projected: Vec<_> = items
                    .drain(selected)
                    .map(|mut item| {
                        let revision = item["question_revision_id"]
                            .as_str()
                            .and_then(|id| id.parse::<Uuid>().ok());
                        if revision.is_some_and(|id| questions.contains_key(&id)) {
                            item["question_state"] = json!("AVAILABLE");
                        } else {
                            item["question_state"] = json!("UNAVAILABLE");
                            item.as_object_mut()
                                .expect("assignment item")
                                .remove("question_revision_id");
                            item.as_object_mut()
                                .expect("assignment item")
                                .remove("option_layouts");
                        }
                        item
                    })
                    .collect();
                value["item_count"] = json!(count);
                value["items"] = if view != View::Summary || input.items.is_some() || show_questions
                {
                    json!(projected)
                } else {
                    Value::Null
                };
                if !matches!(view, View::Study | View::Edit) || input.items.is_some() {
                    value.as_object_mut().unwrap().remove("body");
                }
                let id = records::parse(value["id"].clone())?;
                if show_sources {
                    value["sources"] = json!(
                        assignments::visible_sources(&mut tx, actor, id)
                            .await?
                            .iter()
                            .map(records::Record::response)
                            .collect::<Vec<_>>()
                    );
                }
                if show_reviews {
                    versions::audit_context(&mut tx, actor, id, "ASSIGNMENT", &[], &mut value)
                        .await?;
                }
                value
            }
            Loaded::Paper(revision, paper) => {
                let status = records::record(&mut tx, actor, "papers", revision.object_id)
                    .await
                    .map(|row| row.status)
                    .or_else(|error| {
                        if error.0 == StatusCode::NOT_FOUND {
                            Ok(None)
                        } else {
                            Err(error)
                        }
                    })?;
                let mut value = json!({"id":revision.object_id,"revision_id":revision.id,"version":revision.version,
                    "name":paper.name,"kind":paper.kind,"course_id":paper.course_id,"duration":paper.duration,"status":status,
                    "statistics":statistics(paper.items(), &questions)});
                let selected = &paper.items[slice(paper.items.len(), input.items.as_ref())];
                if view != View::Summary || input.items.is_some() || show_questions || show_scores {
                    value["items"] = json!(selected.iter().map(|item| {
                        let question = item.question_revision_id.and_then(|id| questions.get(&id));
                        let state = match (item.question_revision_id,question) {
                            (None, _) => "MISSING",
                            (Some(_), Some(_)) => "AVAILABLE",
                            _ => "UNAVAILABLE",
                        };
                        let mut value = json!({"id":item.id,"number":item.number,"question_state":state});
                        if let Some(id) = item.question_revision_id.filter(|_| question.is_some()) {
                            value["question_revision_id"] = json!(id);
                        }
                        if show_scores {
                            let (effective, conflict) = item.effective_score(question);
                            value["score"] = json!(item.score);
                            value["effective_score"] = json!(effective);
                            value["score_conflict"] = json!(conflict);
                        }
                        if view == View::Edit && question.is_some() {
                            value["node_scores"] = json!(item.node_scores);
                            value["notes"] = json!(item.notes);
                        }
                        if show_questions && question.is_some() { value["option_layouts"] = json!(item.option_layouts); }
                        value
                    }).collect::<Vec<_>>());
                }
                if input.items.is_none() && matches!(view, View::Study | View::Edit) {
                    value["body"] = json!(paper.body);
                }
                if view == View::Edit {
                    value["notes"] = json!(paper.notes);
                }
                decorate(
                    &mut tx,
                    actor,
                    &revision,
                    &selected
                        .iter()
                        .map(|item| item.id.to_string())
                        .collect::<Vec<_>>(),
                    show_sources,
                    show_reviews,
                    &mut value,
                )
                .await?;
                value
            }
            Loaded::Revision(revision) => {
                let mut value = json!({"id":revision.object_id,"revision_id":revision.id,"version":revision.version,
                    "change_summary":revision.change_summary,"kind":revision.kind});
                if view != View::Summary || show_questions {
                    value["content"] = revision.content.clone();
                }
                decorate(
                    &mut tx,
                    actor,
                    &revision,
                    &[],
                    show_sources,
                    show_reviews,
                    &mut value,
                )
                .await?;
                value
            }
        };
        results.push(json!({"ref":target,"record":value}));
    }
    let mut result = json!({"results":results});
    if show_questions {
        result["questions"] = json!(
            question_contents
                .into_iter()
                .filter(|(id, _)| returned_ids.contains(id))
                .collect::<HashMap<_, _>>()
        );
    }
    if show_solutions {
        result["solutions"] = json!(
            versions::question_solutions(
                &mut tx,
                actor,
                &solution_ids.into_iter().collect::<Vec<_>>()
            )
            .await?
        );
    }
    tx.commit().await?;
    Ok(result)
}

async fn decorate(
    db: &mut PgConnection,
    actor: Actor,
    revision: &versions::Revision,
    item_ids: &[String],
    sources: bool,
    reviews: bool,
    value: &mut Value,
) -> Result<()> {
    if sources && revision.kind != "questions" {
        value["sources"] = json!(
            revision
                .sources(db, actor)
                .await?
                .iter()
                .map(records::Record::response)
                .collect::<Vec<_>>()
        );
    }
    if reviews {
        let target = match revision.kind.as_str() {
            "papers" => "PAPER_REVISION",
            "questions" => "QUESTION_REVISION",
            _ => "SOLUTION_REVISION",
        };
        versions::audit_context(db, actor, revision.id, target, item_ids, value).await?;
    }
    Ok(())
}

pub(super) fn single(target: String, edit: bool) -> Read {
    Read {
        refs: vec![target],
        view: Some(if edit { View::Edit } else { View::Summary }),
        include: vec![],
        items: None,
        history_offset: None,
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Check {
    Completeness,
    Scores,
    References,
    Duplicates,
    SourceCoverage,
    SolutionCoverage,
    PublicationReadiness,
    VersionDiff,
}

impl Check {
    fn name(&self) -> &'static str {
        match self {
            Self::Completeness => "completeness",
            Self::Scores => "scores",
            Self::References => "references",
            Self::Duplicates => "duplicates",
            Self::SourceCoverage => "source_coverage",
            Self::SolutionCoverage => "solution_coverage",
            Self::PublicationReadiness => "publication_readiness",
            Self::VersionDiff => "version_diff",
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Inspect {
    target: String,
    /// An earlier or later version of the same record. Required for version_diff.
    compare_revision_id: Option<Uuid>,
    checks: Option<Vec<Check>>,
}

pub(super) async fn inspect(app: &App, actor: Actor, input: Inspect) -> ToolResult {
    let mut tx = read_transaction(app).await?;
    let (kind, id) = reference(&input.target)?;
    let checks: Option<HashSet<_>> = input
        .checks
        .map(|checks| checks.iter().map(Check::name).collect());
    let enabled = |name| checks.as_ref().is_none_or(|checks| checks.contains(name));
    let mut issues = Vec::new();
    let mut issue = |severity, code, item: Option<&PaperItem>, node: Option<Uuid>| {
        issues.push(json!({
            "severity":severity,"code":code,"item_id":item.map(|item|item.id),
            "number":item.and_then(|item|item.number.as_ref()),"node_id":node,
        }))
    };
    let mut difference = Value::Null;
    let mut stats = Value::Null;
    let (items, revision) = if kind == "assignment" {
        let detail = assignments::detail(&mut tx, actor, id).await?;
        if enabled("source_coverage") && detail["source_ids"].as_array().is_none_or(Vec::is_empty) {
            issue("warning", "NO_VISIBLE_SOURCES", None, None);
        }
        require(
            input.compare_revision_id.is_none(),
            "Assignments do not have version history",
        )?;
        (
            records::parse::<Vec<PaperItem>>(detail["items"].clone())?,
            None,
        )
    } else {
        let revision = revision_for(&mut tx, actor, kind, id).await?;
        let items = if revision.kind == "papers" {
            records::parse::<PaperContent>(revision.snapshot())?.items
        } else {
            Vec::new()
        };
        if enabled("source_coverage")
            && revision.kind != "questions"
            && revision.sources(&mut tx, actor).await?.is_empty()
        {
            issue("warning", "NO_VISIBLE_SOURCES", None, None);
        }
        if enabled("publication_readiness")
            && !records::all_visible(
                &mut tx,
                Actor::default(),
                &[revision.object_id],
                &[Some(revision.id)],
                true,
            )
            .await?
        {
            // A draft record itself is not guest-readable; check its required
            // dependencies independently instead of marking all drafts unpublishable.
            if !versions::public_dependencies(&mut tx, &revision).await? {
                issue("error", "DEPENDENCIES_NOT_PUBLIC", None, None);
            }
        }
        if enabled("version_diff") {
            if let Some(compare) = input.compare_revision_id {
                let previous = versions::accessible(&mut tx, actor, compare).await?;
                require(
                    previous.object_id == revision.object_id,
                    "Compare revisions of the same record",
                )?;
                let old = comparable(&previous)?;
                let new = comparable(&revision)?;
                let fields: HashSet<_> = old
                    .as_object()
                    .into_iter()
                    .flatten()
                    .chain(new.as_object().into_iter().flatten())
                    .map(|(key, _)| key)
                    .collect();
                let mut changed: Vec<_> = fields
                    .into_iter()
                    .filter(|key| old[*key] != new[*key])
                    .collect();
                changed.sort();
                difference = json!({"base_revision_id":previous.id,"revision_id":revision.id,"changed_fields":changed});
            } else if checks
                .as_ref()
                .is_some_and(|checks| checks.contains("version_diff"))
            {
                return Err("version_diff requires compare_revision_id".into());
            }
        }
        (items, Some(revision))
    };
    let mut question_ids: Vec<_> = items
        .iter()
        .filter_map(|item| item.question_revision_id)
        .collect();
    if let Some(row) = &revision
        && row.kind == "questions"
    {
        question_ids.push(row.id);
    }
    let contents = versions::visible_question_contents(&mut tx, actor, &question_ids).await?;
    let questions = contents
        .into_iter()
        .map(|(id, value)| Ok((id, records::parse::<QuestionNode>(value)?)))
        .collect::<Result<HashMap<_, _>>>()?;
    let solved = if enabled("solution_coverage") {
        versions::visible_solution_targets(&mut tx, actor, &question_ids).await?
    } else {
        HashSet::new()
    };
    let mut duplicate_ids = HashSet::new();
    for item in &items {
        let root = item.question_revision_id.and_then(|id| questions.get(&id));
        if enabled("completeness") && item.question_revision_id.is_none() {
            issue("warning", "MISSING_ITEM", Some(item), None);
        }
        if enabled("references") {
            if item.question_revision_id.is_some() && root.is_none() {
                issue("warning", "QUESTION_UNAVAILABLE", Some(item), None);
            } else if item.validate(root).is_err() {
                issue("error", "INVALID_ITEM_DATA", Some(item), None);
            }
        }
        if kind != "assignment" && enabled("scores") {
            let (score, conflict) = item.effective_score(root);
            if score.is_none() {
                issue("warning", "UNKNOWN_SCORE", Some(item), None);
            }
            if conflict {
                issue("error", "SCORE_CONFLICT", Some(item), None);
            }
        }
        if let Some(question_id) = item.question_revision_id
            && let Some(root) = root
        {
            if enabled("duplicates") && !duplicate_ids.insert(question_id) {
                issue("info", "REUSED_QUESTION", Some(item), None);
            }
            for node in root.nodes() {
                if enabled("completeness") && node.content.is_none() {
                    issue("warning", "MISSING_SUBQUESTION", Some(item), Some(node.id));
                }
                if enabled("solution_coverage")
                    && node.atomic().is_some()
                    && !solved.contains(&(question_id, node.id))
                {
                    issue("warning", "MISSING_SOLUTION", Some(item), Some(node.id));
                }
            }
        }
    }
    if let Some(row) = &revision {
        if row.kind == "papers" {
            stats = json!(statistics(items.iter(), &questions));
        }
        if let Some(root) = questions.get(&row.id) {
            for node in root.nodes() {
                if enabled("completeness") && node.content.is_none() {
                    issue("warning", "MISSING_SUBQUESTION", None, Some(node.id));
                }
                if enabled("solution_coverage")
                    && node.atomic().is_some()
                    && !solved.contains(&(row.id, node.id))
                {
                    issue("warning", "MISSING_SOLUTION", None, Some(node.id));
                }
            }
        }
    }
    tx.commit().await?;
    let errors = issues
        .iter()
        .filter(|row| row["severity"] == "error")
        .count();
    let warnings = issues
        .iter()
        .filter(|row| row["severity"] == "warning")
        .count();
    Ok(
        json!({"target":input.target,"summary":{"errors":errors,"warnings":warnings},
        "statistics":stats,"issues":issues,"difference":difference}),
    )
}

fn comparable(revision: &versions::Revision) -> Result<Value> {
    let mut value = revision.snapshot();
    if revision.kind == "papers" {
        let mut paper: PaperContent = records::parse(value)?;
        let references = paper_item_references(&paper.body);
        for (index, (range, _)) in references.into_iter().enumerate().rev() {
            paper
                .body
                .replace_range(range, &format!("item-{}", index + 1));
        }
        value = json!(paper);
        for item in value["items"].as_array_mut().ok_or("Invalid paper items")? {
            item.as_object_mut()
                .ok_or("Invalid paper item")?
                .remove("id");
        }
    }
    Ok(value)
}
