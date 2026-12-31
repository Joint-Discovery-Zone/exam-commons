use super::*;

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct DeleteAssignment {
    /// The assignment UUID from an assignment ref, not an item ID.
    assignment_id: Uuid,
}

pub(super) async fn delete_assignment(
    app: &App,
    actor: Actor,
    input: DeleteAssignment,
) -> ToolResult {
    assignments::delete_owned(app, actor, input.assignment_id).await?;
    Ok(json!({"assignment_id": input.assignment_id, "deleted": true}))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct DeleteSelfTest {
    /// The self-test UUID from a self_test ref, not an item ID.
    self_test_id: Uuid,
}

pub(super) async fn delete_self_test(app: &App, actor: Actor, input: DeleteSelfTest) -> ToolResult {
    self_tests::delete_owned(app, actor, input.self_test_id).await?;
    Ok(json!({"self_test_id": input.self_test_id, "deleted": true}))
}

#[derive(Default, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
enum Dependencies {
    #[default]
    None,
    Selected,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Publish {
    /// A paper, question or solution object ref, not a historical revision ref.
    target: String,
    base_revision_id: Uuid,
    #[serde(default)]
    dependencies: Dependencies,
    #[serde(default)]
    #[schemars(length(max = 500))]
    publish_revision_ids: Vec<Uuid>,
}

pub(super) async fn publish(app: &App, actor: Actor, input: Publish) -> ToolResult {
    let (kind, id) = archive::reference(&input.target)?;
    require(
        matches!(kind, "paper" | "question" | "solution"),
        "Use a paper, question or solution object ref",
    )?;
    let record_kind = archive::versioned_kind(kind).ok_or(NOT_FOUND)?;
    require(
        match input.dependencies {
            Dependencies::None => input.publish_revision_ids.is_empty(),
            Dependencies::Selected => (1..=500).contains(&input.publish_revision_ids.len()),
        },
        "Select dependencies explicitly with dependencies=selected and 1 to 500 revision IDs",
    )?;
    require(
        unique(&input.publish_revision_ids),
        "Duplicate dependency revision",
    )?;
    let mut tx = begin_write(app, actor).await?;
    let rows = versions::publish_selected(
        &mut tx,
        actor,
        record_kind,
        id,
        input.base_revision_id,
        &input.publish_revision_ids,
    )
    .await?;
    let published = rows
        .iter()
        .map(|row| {
            json!({
                "id":row.id, "kind":row.kind, "revision_id":row.current_revision_id,
            })
        })
        .collect::<Vec<_>>();
    tx.commit().await?;
    Ok(
        json!({"target":input.target,"revision_id":input.base_revision_id,"status":"PUBLISHED","published":published}),
    )
}
use sqlx::Acquire;

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[schemars(inline)]
enum Access {
    Public,
    Registered,
    Reviewer,
    Private,
}

impl Access {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Public => "PUBLIC",
            Self::Registered => "REGISTERED",
            Self::Reviewer => "REVIEWER",
            Self::Private => "PRIVATE",
        }
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct RequestAssetUpload {}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct ConfirmAssetUpload {
    /// Upload ticket returned by request_asset_upload, not an asset ID.
    upload_id: Uuid,
    filename: String,
    /// Content-Type used for the direct PUT; use application/pdf for original PDFs.
    mime_type: String,
    /// Actual file size in bytes.
    #[schemars(range(min = 1, max = 52428800))]
    size: u64,
    /// Hex-encoded SHA-256 digest computed by the client from the original bytes.
    #[schemars(length(min = 64, max = 64), regex(pattern = "^[0-9a-fA-F]{64}$"))]
    sha256: String,
    /// Use PRIVATE unless the user has authorized broader sharing.
    access_level: Access,
    /// Required to be true for non-private assets; only set with authorization.
    #[serde(default)]
    share_authorized: bool,
    /// Reuse the same key and parameters when retrying confirmation.
    idempotency_key: String,
}

pub(super) async fn confirm_asset_upload(
    app: &App,
    principal: auth::Principal,
    input: ConfirmAssetUpload,
    payload: Value,
) -> ToolResult {
    const OP: &str = "confirm_asset_upload";
    let (mut tx, cached) =
        operations::begin(app, principal, OP, &input.idempotency_key, &payload).await?;
    if let Some(result) = cached {
        let asset_id = records::parse(result["asset_id"].clone())?;
        records::record(&mut tx, principal.actor, "assets", asset_id).await?;
        tx.commit().await?;
        return Ok(result);
    }
    let row = records::create_in(
        app,
        &mut tx,
        principal.actor,
        "assets",
        json!({
            "upload_id": input.upload_id,
            "filename": input.filename,
            "mime_type": input.mime_type,
            "size": input.size,
            "sha256": input.sha256,
            "access_level": input.access_level.as_str(),
            "share_authorized": input.share_authorized,
        }),
    )
    .await?;
    operations::finish(
        tx,
        principal,
        OP,
        &input.idempotency_key,
        json!({"asset_id": row["id"]}),
    )
    .await
}

#[derive(Deserialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
enum SourceAsset {
    Existing { asset_id: Uuid },
    Link { url: String },
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Source {
    key: String,
    name: String,
    description: Option<String>,
    access_level: Access,
    #[serde(default)]
    assets: Vec<SourceAsset>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Sources {
    sources: Vec<Source>,
    idempotency_key: String,
}

pub(super) async fn register_sources(
    app: &App,
    principal: auth::Principal,
    input: Sources,
    payload: Value,
) -> ToolResult {
    const OP: &str = "register_sources";
    bounded(input.sources.len(), 100)?;
    require(
        unique(input.sources.iter().map(|source| &source.key)),
        "Source keys must be unique",
    )?;
    let (mut tx, cached) =
        operations::begin(app, principal, OP, &input.idempotency_key, &payload).await?;
    if let Some(result) = cached {
        tx.commit().await?;
        return Ok(result);
    }
    let mut output = HashMap::new();
    for source in input.sources {
        require(!source.key.trim().is_empty(), "Source key is required")?;
        require(source.assets.len() <= 100, "Too many source assets")?;
        let result = async {
            let mut assets = Vec::new();
            for asset in source.assets {
                let id = match asset {
                    SourceAsset::Existing { asset_id } => asset_id,
                    SourceAsset::Link { url } => {
                        let row = records::create_in(
                            app,
                            &mut tx,
                            principal.actor,
                            "assets",
                            json!({"url":url,"access_level":source.access_level.as_str()}),
                        )
                        .await?;
                        records::parse(row["id"].clone())?
                    }
                };
                assets.push(id);
            }
            let row = records::create_in(
                app,
                &mut tx,
                principal.actor,
                "sources",
                json!({
                    "name":source.name,"description":source.description,"asset_ids":assets,
                    "access_level":source.access_level.as_str(),
                }),
            )
            .await?;
            Ok::<_, ApiError>(json!({"source_id":row["id"],"asset_ids":assets}))
        }
        .await
        .map_err(|error| ToolError::from(error).at("key", &source.key))?;
        output.insert(source.key, result);
    }
    operations::finish(
        tx,
        principal,
        OP,
        &input.idempotency_key,
        json!({"sources":output}),
    )
    .await
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Change {
    ReplaceStem {
        node_id: Uuid,
        value: Option<String>,
    },
    ReplaceOption {
        node_id: Uuid,
        option_id: Uuid,
        value: Option<String>,
    },
    ReplaceQuestion {
        item_id: Uuid,
        question_revision_id: Option<Uuid>,
    },
    SetScore {
        item_id: Uuid,
        score: Option<String>,
    },
    SetNumber {
        item_id: Uuid,
        number: Option<String>,
    },
    RenamePaper {
        name: String,
    },
    SetCourse {
        course_id: Uuid,
    },
    SetDuration {
        duration: Option<u16>,
    },
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Revise {
    target: String,
    base_revision_id: Uuid,
    changes: Vec<Change>,
    source_ids: Option<Vec<Uuid>>,
    change_summary: Option<String>,
    idempotency_key: String,
}

fn node_mut(root: &mut QuestionNode, id: Uuid) -> Option<&mut QuestionNode> {
    if root.id == id {
        return Some(root);
    }
    match root.content.as_mut()? {
        QuestionContent::Composite(question) => question
            .subquestions
            .iter_mut()
            .find_map(|child| node_mut(&mut child.node, id)),
        _ => None,
    }
}

fn paper_item(paper: &mut PaperContent, id: Uuid) -> Result<&mut PaperItem> {
    paper
        .items
        .iter_mut()
        .find(|item| item.id == id)
        .ok_or_else(|| "Item does not belong to the base revision".into())
}

fn revise_question(root: &mut QuestionNode, change: Change) -> Result<()> {
    match change {
        Change::ReplaceStem { node_id, value } => {
            match node_mut(root, node_id)
                .and_then(|node| node.content.as_mut())
                .ok_or("Question node is missing or empty")?
            {
                QuestionContent::Atomic(node) => node.stem = value,
                QuestionContent::Composite(node) => node.stem = value,
            }
        }
        Change::ReplaceOption {
            node_id,
            option_id,
            value,
        } => {
            let Some(QuestionContent::Atomic(node)) =
                node_mut(root, node_id).and_then(|node| node.content.as_mut())
            else {
                return Err("Expected an atomic question node".into());
            };
            match &mut node.response {
                ResponseType::SingleChoice { options }
                | ResponseType::MultipleChoice { options } => {
                    options
                        .iter_mut()
                        .find(|option| option.id == option_id)
                        .ok_or("Option does not belong to this node")?
                        .content = value;
                }
                _ => return Err("Expected a choice question".into()),
            }
        }
        _ => return Err("Change does not apply to a question".into()),
    }
    Ok(())
}

fn revise_paper(paper: &mut PaperContent, change: Change) -> Result<()> {
    match change {
        Change::ReplaceQuestion {
            item_id,
            question_revision_id,
        } => {
            let item = paper_item(paper, item_id)?;
            if item.question_revision_id != question_revision_id {
                item.question_revision_id = question_revision_id;
                item.node_scores.clear();
                item.option_layouts.clear();
            }
        }
        Change::SetScore { item_id, score } => {
            paper_item(paper, item_id)?.score = score
                .map(|x| x.parse().map_err(|_| "Invalid decimal score"))
                .transpose()?
        }
        Change::SetNumber { item_id, number } => paper_item(paper, item_id)?.number = number,
        Change::RenamePaper { name } => paper.name = name,
        Change::SetCourse { course_id } => paper.course_id = course_id,
        Change::SetDuration { duration } => paper.duration = duration,
        _ => return Err("Change does not apply to a paper".into()),
    }
    Ok(())
}

async fn conflict(
    db: &mut PgConnection,
    actor: Actor,
    kind: &str,
    id: Uuid,
    base: Uuid,
) -> ToolError {
    let mut error = ToolError::new(
        "REVISION_CONFLICT",
        "Base revision changed; read and reconcile before retrying",
    )
    .at("base_revision_id", base)
    .at("retryable", false);
    if let Ok(row) = records::record(db, actor, kind, id).await {
        error = error.at("current_revision_id", row.current_revision_id);
    }
    error
}

pub(super) async fn revise(
    app: &App,
    principal: auth::Principal,
    input: Revise,
    payload: Value,
) -> ToolResult {
    const OP: &str = "revise_archive";
    require(
        input.changes.len() <= 100 && (!input.changes.is_empty() || input.source_ids.is_some()),
        "Supply changes or source_ids",
    )?;
    let (kind, id) = archive::reference(&input.target)?;
    let kind = match kind {
        "paper" => "papers",
        "question" => "questions",
        _ => {
            return Err(
                "Expected paper:UUID or question:UUID; use save_solutions for solutions".into(),
            );
        }
    };
    let actor = principal.actor;
    let (mut tx, cached) =
        operations::begin(app, principal, OP, &input.idempotency_key, &payload).await?;
    if let Some(result) = cached {
        tx.commit().await?;
        return Ok(result);
    }
    let current = records::record(&mut tx, actor, kind, id).await?;
    if current.current_revision_id != Some(input.base_revision_id) {
        return Err(conflict(&mut tx, actor, kind, id, input.base_revision_id).await);
    }
    let base = versions::accessible(&mut tx, actor, input.base_revision_id).await?;
    let content = if kind == "papers" {
        let mut paper = records::parse(base.snapshot())?;
        for (index, change) in input.changes.into_iter().enumerate() {
            revise_paper(&mut paper, change)
                .map_err(|error| ToolError::from(error).at("change", index + 1))?;
        }
        json!(paper)
    } else {
        require(
            input.source_ids.is_none(),
            "Question revisions do not accept source_ids",
        )?;
        let mut root = records::parse(base.content)?;
        for (index, change) in input.changes.into_iter().enumerate() {
            revise_question(&mut root, change)
                .map_err(|error| ToolError::from(error).at("change", index + 1))?;
        }
        json!(root)
    };
    let mut edit = json!({"base_revision_id":input.base_revision_id,"content":content,"change_summary":input.change_summary});
    if let Some(ids) = input.source_ids {
        edit["source_ids"] = json!(ids);
    }
    let revision = match versions::edit_in(&mut tx, actor, kind, id, edit).await {
        Ok(revision) => revision,
        Err(error) if error.0 == StatusCode::CONFLICT => {
            return Err(conflict(&mut tx, actor, kind, id, input.base_revision_id).await);
        }
        Err(error) => return Err(error.into()),
    };
    operations::finish(
        tx,
        principal,
        OP,
        &input.idempotency_key,
        json!({"id":id,"revision_id":revision["id"],"version":revision["version"]}),
    )
    .await
}

#[derive(Deserialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
pub(super) enum ItemRef {
    /// An item UUID or a unique printed item number.
    Text(String),
    /// Exact one-based item position.
    Position { position: usize },
}

#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
enum CompactAnswer {
    Text(String),
    Boolean(bool),
    Strings(Vec<String>),
    Blanks(Vec<Blank>),
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Blank {
    index: usize,
    /// One or more exact plain-text answers for this blank; no Markdown or LaTeX rendering.
    accepted_answers: Vec<String>,
    notes: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(inline)]
struct SolutionTarget {
    paper_revision_id: Uuid,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Solution {
    item: ItemRef,
    /// Dotted 1-based subquestion path or UUID. Defaults to root.
    node: Option<String>,
    answer: Option<CompactAnswer>,
    title: Option<String>,
    explanation: Option<String>,
    notes: Option<String>,
    source_ids: Option<Vec<Uuid>>,
    solution_id: Option<Uuid>,
    base_revision_id: Option<Uuid>,
    change_summary: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Solutions {
    target: SolutionTarget,
    solutions: Vec<Solution>,
    status: Option<documents::Status>,
    atomic: Option<bool>,
    idempotency_key: String,
}

pub(super) fn find_item<'a, T>(
    items: &'a [T],
    reference: &ItemRef,
    id: impl Fn(&T) -> Uuid,
    number: impl Fn(&T) -> Option<&str>,
) -> std::result::Result<&'a T, ToolError> {
    let ItemRef::Text(text) = reference else {
        let ItemRef::Position { position } = reference else {
            unreachable!()
        };
        return position
            .checked_sub(1)
            .and_then(|pos| items.get(pos))
            .ok_or_else(|| "Item position is outside the available range".into());
    };
    if let Ok(uuid) = text.parse::<Uuid>()
        && let Some(item) = items.iter().find(|item| id(item) == uuid)
    {
        return Ok(item);
    }
    let matches: Vec<_> = items
        .iter()
        .filter(|item| number(item) == Some(text.as_str()))
        .collect();
    match matches.as_slice() {
        [item] => Ok(item),
        [] => Err("Item not found".into()),
        _ => Err(
            ToolError::new("AMBIGUOUS_ITEM", "Use an item UUID or a one-based position").at(
                "candidates",
                matches.iter().copied().map(id).collect::<Vec<_>>(),
            ),
        ),
    }
}

fn answer(input: CompactAnswer, node: &QuestionNode, item: &PaperItem) -> Result<Answer> {
    let atomic = node
        .atomic()
        .ok_or("Solution must target an atomic question node")?;
    // Paper presentation relabels the final display order A, B, ..., AA.
    let options = documents::displayed_options(node, &item.option_layouts);
    let option_id = |label: String| documents::displayed_option(&options, &label);
    match (&atomic.response, input) {
        (ResponseType::SingleChoice { .. }, CompactAnswer::Text(value)) => {
            Ok(Answer::SingleChoice {
                correct_option_id: option_id(value)?,
            })
        }
        (ResponseType::MultipleChoice { .. }, CompactAnswer::Strings(values)) => {
            Ok(Answer::MultipleChoice {
                correct_option_ids: values.into_iter().map(option_id).collect::<Result<_>>()?,
            })
        }
        (ResponseType::TrueFalse {}, CompactAnswer::Boolean(correct)) => {
            Ok(Answer::TrueFalse { correct })
        }
        (ResponseType::Subjective, CompactAnswer::Text(content)) => {
            Ok(Answer::Subjective { content })
        }
        (ResponseType::FillBlank, CompactAnswer::Strings(values)) => Ok(Answer::FillBlank {
            blanks: values
                .into_iter()
                .enumerate()
                .map(|(index, text)| BlankAnswer {
                    index: index + 1,
                    accepted_answers: vec![text],
                    notes: None,
                })
                .collect(),
        }),
        (ResponseType::FillBlank, CompactAnswer::Blanks(values)) => Ok(Answer::FillBlank {
            blanks: values
                .into_iter()
                .map(|blank| BlankAnswer {
                    index: blank.index,
                    accepted_answers: blank.accepted_answers,
                    notes: blank.notes,
                })
                .collect(),
        }),
        _ => Err("Answer representation does not match this question type".into()),
    }
}

async fn write_solution(
    db: &mut PgConnection,
    actor: Actor,
    input: Solution,
    item: &PaperItem,
    root: &QuestionNode,
    status: &Option<documents::Status>,
) -> ToolResult {
    let question = item
        .question_revision_id
        .ok_or("Cannot solve a missing question")?;
    let node = documents::node_at(root, input.node.as_deref())?;
    let atomic = node
        .atomic()
        .ok_or("Solution must target an atomic question node")?;
    let content = SolutionContent {
        title: input.title,
        answer: input
            .answer
            .map(|value| answer(value, node, item))
            .transpose()?,
        explanation: input.explanation,
        notes: input.notes,
    };
    content.validate(atomic)?;
    let (id, revision_id, warnings) = if let Some(id) = input.solution_id {
        let base = input
            .base_revision_id
            .ok_or("A solution update requires base_revision_id")?;
        let row = records::record(db, actor, "solutions", id).await?;
        require(
            row.data["question_revision_id"] == json!(question)
                && row.data["question_node_id"] == json!(node.id),
            "The existing solution targets a different question or node",
        )?;
        if row.current_revision_id != Some(base) {
            return Err(conflict(db, actor, "solutions", id, base).await);
        }
        let changed = versions::edit_in(db,actor,"solutions",id,json!({
            "base_revision_id":base,"content":content,"source_ids":input.source_ids,"change_summary":input.change_summary,
        })).await;
        let changed = match changed {
            Ok(changed) => changed,
            Err(error) if error.0 == StatusCode::CONFLICT => {
                return Err(conflict(db, actor, "solutions", id, base).await);
            }
            Err(error) => return Err(error.into()),
        };
        (
            json!(id),
            changed["id"].clone(),
            changed["warnings"].clone(),
        )
    } else {
        require(
            input.base_revision_id.is_none(),
            "base_revision_id requires solution_id",
        )?;
        let new = versions::create(db,actor,"solutions",Uuid::new_v4(),json!({
            "question_revision_id":question,"question_node_id":node.id,"content":content,"status":status,
            "source_ids":input.source_ids.unwrap_or_default(),"change_summary":input.change_summary,
        })).await?;
        (
            new["id"].clone(),
            new["current_revision_id"].clone(),
            new["warnings"].clone(),
        )
    };
    Ok(
        json!({"item_id":item.id,"node_id":node.id,"solution_id":id,"revision_id":revision_id,
        "warnings":warnings}),
    )
}

pub(super) async fn save_solutions(
    app: &App,
    principal: auth::Principal,
    input: Solutions,
    payload: Value,
) -> ToolResult {
    const OP: &str = "save_solutions";
    bounded(input.solutions.len(), 150)?;
    require(
        unique(
            input
                .solutions
                .iter()
                .filter_map(|solution| solution.solution_id),
        ),
        "A solution can be edited only once per batch",
    )?;
    let (mut tx, cached) =
        operations::begin(app, principal, OP, &input.idempotency_key, &payload).await?;
    if let Some(result) = cached {
        tx.commit().await?;
        return Ok(result);
    }
    let actor = principal.actor;
    let revision = archive::revision_for(
        &mut tx,
        actor,
        "paper_revision",
        input.target.paper_revision_id,
    )
    .await?;
    let paper: PaperContent = records::parse(revision.snapshot())?;
    let ids: Vec<_> = paper
        .items()
        .filter_map(|item| item.question_revision_id)
        .collect();
    let roots = versions::visible_question_contents(&mut tx, actor, &ids)
        .await?
        .into_iter()
        .map(|(id, content)| Ok((id, records::parse::<QuestionNode>(content)?)))
        .collect::<Result<HashMap<_, _>>>()?;
    let mut results = Vec::new();
    let atomic = input.atomic.unwrap_or(true);
    for (index, solution) in input.solutions.into_iter().enumerate() {
        let mut entry = tx.begin().await?;
        let result = async {
            let item = find_item(
                &paper.items,
                &solution.item,
                |item| item.id,
                |item| item.number.as_deref(),
            )?;
            let question = item
                .question_revision_id
                .ok_or("Cannot solve a missing question")?;
            let root = roots.get(&question).ok_or(NOT_FOUND)?;
            write_solution(&mut entry, actor, solution, item, root, &input.status).await
        }
        .await;
        match result {
            Ok(result) => {
                // Force deferred references to be checked before releasing this savepoint.
                sqlx::query("set constraints all immediate")
                    .execute(&mut *entry)
                    .await?;
                sqlx::query("set constraints all deferred")
                    .execute(&mut *entry)
                    .await?;
                entry.commit().await?;
                results.push(json!({"index":index+1,"result":result}));
            }
            Err(error) => {
                entry.rollback().await?;
                if atomic || error.0["code"] == "SERVICE_UNAVAILABLE" {
                    return Err(error.at("index", index + 1));
                }
                results.push(json!({"index":index+1,"error":error.0}));
            }
        }
    }
    operations::finish(
        tx,
        principal,
        OP,
        &input.idempotency_key,
        json!({"results":results}),
    )
    .await
}
