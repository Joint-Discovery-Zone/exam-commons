use super::*;
use operations::{Execution, Mode};
use rust_decimal::Decimal;
use sqlx::Acquire;

#[derive(Clone, Copy, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum QuestionType {
    SingleChoice,
    MultipleChoice,
    TrueFalse,
    FillBlank,
    Subjective,
    Composite,
    Missing,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Question {
    r#type: QuestionType,
    stem: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    options: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    subquestions: Vec<Child>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tag_ids: Vec<Uuid>,
    notes: Option<String>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Child {
    label: Option<String>,
    question: Question,
}

impl Question {
    pub(super) fn build(&self, depth: usize) -> Result<QuestionNode> {
        require(depth <= 12, "Question nesting exceeds 12 levels")?;
        let has_options = matches!(
            self.r#type,
            QuestionType::SingleChoice | QuestionType::MultipleChoice
        );
        let composite = matches!(self.r#type, QuestionType::Composite);
        require(
            has_options == !self.options.is_empty(),
            "Only choice questions accept options and they require options",
        )?;
        require(
            composite == !self.subquestions.is_empty(),
            "Only composite questions accept subquestions and they require children",
        )?;
        require(
            !composite || self.tag_ids.is_empty(),
            "Only atomic questions accept tags",
        )?;
        let content = match self.r#type {
            QuestionType::Missing => {
                require(
                    depth > 0
                        && self.stem.is_none()
                        && self.notes.is_none()
                        && self.tag_ids.is_empty(),
                    "MISSING represents an empty subquestion; use missing: true for a paper item",
                )?;
                None
            }
            QuestionType::Composite => Some(QuestionContent::Composite(CompositeQuestion {
                stem: self.stem.clone(),
                notes: self.notes.clone(),
                subquestions: self
                    .subquestions
                    .iter()
                    .map(|child| {
                        Ok(SubQuestion {
                            label: child.label.clone(),
                            node: child.question.build(depth + 1)?,
                        })
                    })
                    .collect::<Result<_>>()?,
            })),
            kind => {
                let options = || {
                    self.options
                        .iter()
                        .map(|content| QuestionOption {
                            id: Uuid::new_v4(),
                            label: None,
                            content: Some(content.clone()),
                        })
                        .collect()
                };
                let response = match kind {
                    QuestionType::SingleChoice => ResponseType::SingleChoice { options: options() },
                    QuestionType::MultipleChoice => {
                        ResponseType::MultipleChoice { options: options() }
                    }
                    QuestionType::TrueFalse => ResponseType::TrueFalse {},
                    QuestionType::FillBlank => ResponseType::FillBlank,
                    QuestionType::Subjective => ResponseType::Subjective,
                    _ => unreachable!(),
                };
                Some(QuestionContent::Atomic(AtomicQuestion {
                    response,
                    stem: self.stem.clone(),
                    tag_ids: self.tag_ids.clone(),
                    notes: self.notes.clone(),
                }))
            }
        };
        Ok(QuestionNode {
            id: Uuid::new_v4(),
            content,
        })
    }
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Layout {
    /// root, a dotted 1-based child path (2.1), or an existing node UUID.
    node: Option<String>,
    /// Original option labels in display order (e.g. ["B","A","C"]).
    order: Vec<String>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Block {
    /// Markdown paragraph/section. Not combined with item fields.
    markdown: Option<String>,
    /// Request-local item identifier; required if targeted by reuse_local or a resolution.
    key: Option<String>,
    number: Option<String>,
    /// Exact decimal points, as a string (null means unknown).
    score: Option<String>,
    /// Map from dotted 1-based child paths to decimal points.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    node_scores: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    option_layouts: Vec<Layout>,
    notes: Option<String>,
    question: Option<Question>,
    reuse_revision_id: Option<Uuid>,
    /// Reuse another item key in the same batch; cycles and missing targets are rejected.
    reuse_local: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    missing: bool,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(super) enum Status {
    Draft,
    Published,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Paper {
    name: String,
    course_id: Uuid,
    /// MIDTERM, FINAL, or OTHER.
    kind: String,
    duration: Option<u16>,
    notes: Option<String>,
    status: Option<Status>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Resolution {
    Reuse { key: String, revision_id: Uuid },
    Replace { key: String, question: Question },
    Missing { key: String },
    SetScore { key: String, score: Option<String> },
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub(super) struct Import {
    #[serde(flatten)]
    execution: Execution,
    paper: Option<Paper>,
    blocks: Option<Vec<Block>>,
    /// Source IDs returned by register_sources, not asset or upload IDs.
    source_ids: Option<Vec<Uuid>>,
    change_summary: Option<String>,
    #[serde(default)]
    resolutions: Vec<Resolution>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub(super) struct Assignment {
    #[serde(flatten)]
    execution: Execution,
    assignment_id: Option<Uuid>,
    name: Option<String>,
    course_id: Option<Uuid>,
    is_public: Option<bool>,
    blocks: Option<Vec<Block>>,
    source_ids: Option<Vec<Uuid>>,
    #[serde(default)]
    resolutions: Vec<Resolution>,
}

pub(super) fn node_at<'a>(root: &'a QuestionNode, path: Option<&str>) -> Result<&'a QuestionNode> {
    let Some(path) = path.filter(|path| *path != "root") else {
        return Ok(root);
    };
    if let Ok(id) = path.parse::<Uuid>() {
        return root
            .nodes()
            .into_iter()
            .find(|node| node.id == id)
            .ok_or_else(|| "Question node not found".into());
    }
    let mut node = root;
    for part in path.split('.') {
        let index = part
            .parse::<usize>()
            .ok()
            .and_then(|i| i.checked_sub(1))
            .ok_or("Invalid node path")?;
        node = match &node.content {
            Some(QuestionContent::Composite(composite)) => {
                composite.subquestions.get(index).map(|child| &child.node)
            }
            _ => None,
        }
        .ok_or("Question node not found")?;
    }
    Ok(node)
}

pub(super) fn option_label(position: usize) -> String {
    let mut position = position + 1;
    let mut label = Vec::new();
    while position > 0 {
        position -= 1;
        label.push(char::from(b'A' + (position % 26) as u8));
        position /= 26;
    }
    label.into_iter().rev().collect()
}

pub(super) fn displayed_options(node: &QuestionNode, layouts: &[OptionLayout]) -> Vec<Uuid> {
    let options = node
        .atomic()
        .and_then(|node| node.response.options())
        .unwrap_or_default();
    if let Some(layout) = layouts
        .iter()
        .find(|layout| layout.question_node_id == node.id)
    {
        layout
            .options
            .iter()
            .map(|option| option.option_id)
            .collect()
    } else {
        options.iter().map(|option| option.id).collect()
    }
}

pub(super) fn displayed_option(options: &[Uuid], label: &str) -> Result<Uuid> {
    let label = label.trim().to_ascii_uppercase();
    options
        .iter()
        .copied()
        .enumerate()
        .find(|(position, _)| option_label(*position) == label)
        .map(|(_, id)| id)
        .ok_or_else(|| "Unknown displayed option label".into())
}

fn decimal(value: &str) -> Result<Decimal> {
    value.parse().map_err(|_| "Invalid decimal score".into())
}

fn layout(input: &Layout, root: &QuestionNode) -> Result<OptionLayout> {
    let node = node_at(root, input.node.as_deref())?;
    let choices = node
        .atomic()
        .and_then(|q| q.response.options())
        .ok_or("Layout requires a choice node")?;
    let options = input
        .order
        .iter()
        .map(|label| {
            let mut matches = choices.iter().enumerate().filter(|(i, choice)| {
                choice.label.clone().unwrap_or_else(|| option_label(*i)) == *label
            });
            let (_, choice) = matches.next().ok_or("Unknown original option label")?;
            require(matches.next().is_none(), "Ambiguous option label")?;
            Ok(OptionPlacement {
                option_id: choice.id,
                label: None,
            })
        })
        .collect::<Result<_>>()?;
    Ok(OptionLayout {
        question_node_id: node.id,
        options,
    })
}

struct Compiled {
    body: String,
    items: Vec<PaperItem>,
    questions: Vec<Value>,
    keys: Vec<Option<String>>,
    duplicates: Vec<Value>,
}

pub(super) fn signature(mut value: Value) -> String {
    fn normalize(node: &mut Value) {
        if let Some(fields) = node.as_object_mut() {
            fields.remove("id");
        }
        let data = &mut node["content"]["data"];
        if let Some(options) = data.get_mut("options").and_then(Value::as_array_mut) {
            for option in options {
                option
                    .as_object_mut()
                    .expect("question option object")
                    .remove("id");
            }
        }
        if let Some(tags) = data.get_mut("tag_ids").and_then(Value::as_array_mut) {
            tags.sort_by_key(Value::to_string);
        }
        if let Some(children) = data.get_mut("subquestions").and_then(Value::as_array_mut) {
            for child in children {
                normalize(&mut child["node"]);
            }
        }
    }
    normalize(&mut value);
    value.to_string()
}

async fn exact_matches(
    db: &mut PgConnection,
    actor: Actor,
    questions: &[(String, Uuid, Value)],
    preview: bool,
) -> std::result::Result<Vec<Value>, ToolError> {
    if questions.is_empty() {
        return Ok(vec![]);
    }
    let stems: Vec<_> = questions
        .iter()
        .map(|(_, _, content)| {
            content
                .pointer("/content/data/stem")
                .and_then(Value::as_str)
                .unwrap_or_default()
        })
        .collect();
    // Compare complete question structures after stripping only generated identities.
    let mut by_structure: HashMap<String, Vec<Uuid>> = HashMap::new();
    if preview {
        use futures_util::TryStreamExt;
        let shapes: HashSet<_> = questions
            .iter()
            .map(|(_, _, content)| signature(content.clone()))
            .collect();
        let mut candidates = sqlx::query_as::<_, (Uuid, Value)>(concat!(
        "select r.id,r.content from archive.revisions r join archive.objects o on o.id=r.object_id
         where o.kind='questions' and coalesce(r.content#>>'{content,data,stem}','')=any($4)
         and ", records::visible_predicate!(), " and ",
        records::dependencies_visible!("select o.id,r.id"),
        " order by r.created_at desc,r.id"
    ))
        .bind(actor.id)
        .bind(actor.admin)
        .bind(actor.reviewer)
        .bind(&stems)
        .fetch(db);
        while let Some((id, content)) = candidates.try_next().await? {
            let content: QuestionNode = records::parse(content)?;
            let shape = signature(json!(content));
            if shapes.contains(&shape) {
                let ids = by_structure.entry(shape).or_default();
                if ids.len() < 5 {
                    ids.push(id);
                }
            }
        }
    }
    let mut local = HashMap::new();
    let mut issues = Vec::new();
    for (key, _, content) in questions {
        let shape = signature(content.clone());
        if let Some(first) = local.get(&shape) {
            issues.push(json!({"code":"DUPLICATE_IN_BATCH","key":key,"reuse_local":first}));
        } else {
            local.insert(shape.clone(), key);
        }
        if let Some(ids) = by_structure.get(&shape) {
            issues.push(json!({"code":"EXACT_MATCH","key":key,"revision_ids":ids}));
        }
    }
    Ok(issues)
}

fn resolved_revision(
    index: usize,
    blocks: &[Block],
    keys: &HashMap<&str, usize>,
    revisions: &[Option<Uuid>],
) -> Result<Option<Uuid>> {
    let mut position = index;
    let mut visited = HashSet::new();
    while let Some(key) = &blocks[position].reuse_local {
        require(visited.insert(position), "Cyclic reuse_local reference")?;
        position = *keys.get(key.as_str()).ok_or("Unknown reuse_local key")?;
    }
    let revision = revisions[position];
    require(
        index == position || revision.is_some(),
        "Cannot reuse a missing item",
    )?;
    Ok(revision)
}

async fn compile(
    db: &mut PgConnection,
    actor: Actor,
    blocks: &[Block],
    assignment: bool,
    preview: bool,
) -> std::result::Result<Compiled, ToolError> {
    bounded(blocks.len(), 300)?;
    let ids = blocks
        .iter()
        .filter_map(|b| b.reuse_revision_id)
        .collect::<Vec<_>>();
    let mut roots = versions::visible_question_contents(db, actor, &ids)
        .await?
        .into_iter()
        .map(|(id, value)| Ok((id, records::parse::<QuestionNode>(value)?)))
        .collect::<Result<HashMap<_, _>>>()?;
    let mut markdown = Vec::new();
    let mut items = Vec::new();
    let mut keys = Vec::new();
    let mut positions = HashMap::new();
    let mut revisions = Vec::with_capacity(blocks.len());
    let mut new_questions = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        let prepare = || -> Result<Option<QuestionNode>> {
            if let Some(key) = &block.key {
                require(!key.trim().is_empty(), "Item key must not be empty")?;
            }
            let root = block
                .question
                .as_ref()
                .map(|question| question.build(0))
                .transpose()?;
            if let Some(root) = &root {
                root.validate()?;
            }
            Ok(root)
        };
        let error_at = |error: ApiError| {
            ToolError::from(error)
                .at("block", index + 1)
                .at("key", &block.key)
        };
        if let Some(key) = &block.key
            && positions.insert(key.as_str(), index).is_some()
        {
            return Err(error_at("Item keys must be unique".into()));
        }
        let revision = if let Some(root) = prepare().map_err(error_at)? {
            let id = Uuid::new_v4();
            let key = block
                .key
                .clone()
                .unwrap_or_else(|| format!("block:{}", index + 1));
            new_questions.push((key, id, json!(root)));
            roots.insert(id, root);
            Some(id)
        } else {
            block.reuse_revision_id
        };
        revisions.push(revision);
    }
    let mut unknown_scores = 0usize;
    for (index, block) in blocks.iter().enumerate() {
        let error_at = |error: ToolError| error.at("block", index + 1).at("key", &block.key);
        let result = (|| -> Result<()> {
            let variant_count = usize::from(block.question.is_some())
                + usize::from(block.reuse_revision_id.is_some())
                + usize::from(block.reuse_local.is_some())
                + usize::from(block.missing);
            if let Some(text) = &block.markdown {
                require(
                    variant_count == 0
                        && block.key.is_none()
                        && block.number.is_none()
                        && block.notes.is_none()
                        && block.score.is_none()
                        && block.node_scores.is_empty()
                        && block.option_layouts.is_empty(),
                    "Markdown blocks cannot also contain item fields",
                )?;
                require(
                    paper_item_references(text).is_empty(),
                    "Use an item block instead of a Markdown item placeholder",
                )?;
                markdown.push(text.clone());
                return Ok(());
            }
            require(
                variant_count == 1,
                "Choose exactly one of question, reuse_revision_id, reuse_local or missing",
            )?;
            require(
                !assignment
                    || (!block.missing && block.score.is_none() && block.node_scores.is_empty()),
                "Assignments do not support missing items or scores",
            )?;
            let revision = resolved_revision(index, blocks, &positions, &revisions)?;
            let root = revision
                .map(|id| {
                    roots
                        .get(&id)
                        .ok_or("Question revision not found or not visible")
                })
                .transpose()?;
            let id = Uuid::new_v4();
            let mut item = PaperItem {
                id,
                number: block.number.clone(),
                question_revision_id: revision,
                notes: block.notes.clone(),
                score: block.score.as_deref().map(decimal).transpose()?,
                node_scores: vec![],
                option_layouts: vec![],
            };
            for (path, score) in &block.node_scores {
                let node = node_at(
                    root.ok_or("Missing question cannot have node scores")?,
                    Some(path),
                )?;
                item.node_scores.push(NodeScore {
                    question_node_id: node.id,
                    score: decimal(score)?,
                });
            }
            item.node_scores.sort_by_key(|score| score.question_node_id);
            for input in &block.option_layouts {
                item.option_layouts.push(layout(
                    input,
                    root.ok_or("Missing question cannot have option layouts")?,
                )?);
            }
            item.validate(root)?;
            if !assignment && item.effective_score(root).0.is_none() {
                unknown_scores += 1;
            }
            keys.push(block.key.clone());
            markdown.push(format!("::question{{item=\"{id}\"}}"));
            items.push(item);
            Ok(())
        })();
        result.map_err(|error| error_at(error.into()))?;
    }
    let mut duplicates = exact_matches(db, actor, &new_questions, preview).await?;
    if unknown_scores > 0 {
        duplicates.push(json!({"code":"UNKNOWN_SCORES","count":unknown_scores}));
    }
    Ok(Compiled {
        body: markdown.join("\n\n"),
        items,
        keys,
        duplicates,
        questions: new_questions
            .into_iter()
            .map(|(_, id, content)| json!({"revision_id":id,"content":content}))
            .collect(),
    })
}

fn resolve(blocks: &mut [Block], resolutions: Vec<Resolution>) -> Result<()> {
    let mut seen = HashSet::new();
    for resolution in resolutions {
        let key = match &resolution {
            Resolution::Reuse { key, .. }
            | Resolution::Replace { key, .. }
            | Resolution::Missing { key }
            | Resolution::SetScore { key, .. } => key,
        };
        let scoring = matches!(&resolution, Resolution::SetScore { .. });
        require(
            seen.insert((key.clone(), scoring)),
            "Conflicting resolutions for this item key",
        )?;
        let mut candidates = blocks
            .iter_mut()
            .filter(|block| block.key.as_ref() == Some(key));
        let block = candidates.next().ok_or("Unknown resolution key")?;
        require(candidates.next().is_none(), "Ambiguous resolution key")?;
        let resolution = match resolution {
            Resolution::SetScore { score, .. } => {
                block.score = score;
                continue;
            }
            resolution => resolution,
        };
        block.question = None;
        block.reuse_local = None;
        block.reuse_revision_id = None;
        block.missing = false;
        match resolution {
            Resolution::Reuse { revision_id, .. } => block.reuse_revision_id = Some(revision_id),
            Resolution::Replace { question, .. } => block.question = Some(question),
            Resolution::Missing { .. } => {
                block.missing = true;
                block.node_scores.clear();
                block.option_layouts.clear();
            }
            Resolution::SetScore { .. } => unreachable!(),
        }
    }
    Ok(())
}

pub(super) enum Document {
    Paper(Import),
    Assignment(Assignment),
}

impl Document {
    fn operation(&self) -> &'static str {
        match self {
            Self::Paper(_) => "import_paper",
            Self::Assignment(_) => "save_assignment",
        }
    }

    fn execution(&self) -> &Execution {
        match self {
            Self::Paper(input) => &input.execution,
            Self::Assignment(input) => &input.execution,
        }
    }

    fn payload(&self) -> Value {
        match self {
            Self::Paper(input) => json!(input),
            Self::Assignment(input) => json!(input),
        }
    }

    fn apply_plan(self, payload: Value) -> Result<Self> {
        match self {
            Self::Paper(input) => {
                require(
                    input.paper.is_none()
                        && input.blocks.is_none()
                        && input.source_ids.is_none()
                        && input.change_summary.is_none(),
                    "With plan_id, supply only mode, idempotency_key and resolutions",
                )?;
                let mut saved: Import = records::parse(payload)?;
                saved.resolutions = input.resolutions;
                Ok(Self::Paper(saved))
            }
            Self::Assignment(input) => {
                require(
                    input.name.is_none()
                        && input.assignment_id.is_none()
                        && input.course_id.is_none()
                        && input.is_public.is_none()
                        && input.blocks.is_none()
                        && input.source_ids.is_none(),
                    "With plan_id, supply only mode, idempotency_key and resolutions",
                )?;
                let mut saved: Assignment = records::parse(payload)?;
                saved.resolutions = input.resolutions;
                Ok(Self::Assignment(saved))
            }
        }
    }

    async fn write(
        mut self,
        db: &mut PgConnection,
        actor: Actor,
        preview: bool,
        include_item_refs: bool,
    ) -> ToolResult {
        let assignment = matches!(&self, Self::Assignment(_));
        let (mut blocks, resolutions) = match self {
            Self::Paper(ref mut input) => {
                (input.blocks.take(), std::mem::take(&mut input.resolutions))
            }
            Self::Assignment(ref mut input) => {
                (input.blocks.take(), std::mem::take(&mut input.resolutions))
            }
        };
        let blocks = blocks.as_mut().ok_or("Missing blocks")?;
        resolve(blocks, resolutions)?;
        let compiled = compile(db, actor, blocks, assignment, preview).await?;
        let count = compiled.items.len();
        let new_count = compiled.questions.len();
        let missing = compiled
            .items
            .iter()
            .filter(|item| item.question_revision_id.is_none())
            .count();
        let (id, revision, status, items) = match self {
            Self::Paper(input) => {
                let metadata = input.paper.ok_or("Missing paper metadata")?;
                let response = versions::create(db, actor, "papers", Uuid::new_v4(), json!({
                    "content": {
                        "name":metadata.name, "course_id":metadata.course_id, "kind":metadata.kind,
                        "duration":metadata.duration, "notes":metadata.notes, "body":compiled.body,
                        "items":compiled.items
                    },
                    "status":metadata.status,"source_ids":input.source_ids.unwrap_or_default(),
                    "change_summary":input.change_summary, "new_questions":compiled.questions,
                })).await?;
                (
                    response["id"].clone(),
                    response["current_revision_id"].clone(),
                    response["status"].clone(),
                    response["current_revision"]["items"].clone(),
                )
            }
            Self::Assignment(input) => {
                let items: Vec<_> = compiled.items.iter().map(|item| json!({
                    "id":item.id,"number":item.number,"question_revision_id":item.question_revision_id,
                    "notes":item.notes,"option_layouts":item.option_layouts,
                })).collect();
                let response = assignments::save_in(db, actor, input.assignment_id, records::parse(json!({
                    "name":input.name.ok_or("Missing assignment name")?,"course_id":input.course_id.ok_or("Missing assignment course_id")?,
                    "is_public":input.is_public.unwrap_or(false),"source_ids":input.source_ids,
                    "body":compiled.body,"items":items,"new_questions":compiled.questions,
                }))?).await?;
                (
                    response["id"].clone(),
                    Value::Null,
                    if response["is_public"] == true {
                        json!("PUBLIC")
                    } else {
                        json!("PRIVATE")
                    },
                    response["items"].clone(),
                )
            }
        };
        let resource_uri = if assignment {
            format!(
                "exam://assignments/{}",
                id.as_str().ok_or("Missing assignment ID")?
            )
        } else {
            format!(
                "exam://revisions/{}",
                revision.as_str().ok_or("Missing paper revision ID")?
            )
        };
        let mut result = json!({"id":id,"revision_id":revision,"status":status,"items":count,
            "new_questions":new_count,"reused_questions":count-missing-new_count,
            "missing":missing,"warnings":compiled.duplicates,"resource_uri":resource_uri});
        if include_item_refs {
            let keys: HashMap<_, _> = compiled
                .keys
                .into_iter()
                .zip(items.as_array().into_iter().flatten())
                .filter_map(|(key, item)| {
                    key.map(|key| (key, json!({
                "item_id":item["id"], "question_revision_id":item["question_revision_id"]
            })))
                })
                .collect();
            result["keys"] = json!(keys);
        }
        Ok(result)
    }

    pub(super) async fn execute(self, app: &App, principal: auth::Principal) -> ToolResult {
        let operation = self.operation();
        let execution = self.execution();
        let plan_id = execution.plan_id;
        let include_item_refs = execution.include_item_refs.unwrap_or(false);
        let inline_resolutions = match &self {
            Self::Paper(input) => !input.resolutions.is_empty(),
            Self::Assignment(input) => !input.resolutions.is_empty(),
        };
        require(
            plan_id.is_some() || !inline_resolutions,
            "Resolutions require a plan_id",
        )?;
        let payload = self.payload();
        match execution.mode.unwrap_or(Mode::Commit) {
            Mode::Preview => {
                require(
                    plan_id.is_none() && execution.idempotency_key.is_none(),
                    "Preview does not accept plan_id or idempotency_key",
                )?;
                let mut tx = begin_write(app, principal.actor).await?;
                let mut trial = tx.begin().await?;
                let result = self.write(&mut trial, principal.actor, true, false).await;
                if result.is_ok() {
                    sqlx::query("set constraints all immediate")
                        .execute(&mut *trial)
                        .await?;
                }
                trial.rollback().await?;
                let review = match result {
                    Ok(mut summary) => {
                        for key in ["id", "revision_id", "resource_uri"] {
                            summary
                                .as_object_mut()
                                .expect("document summary")
                                .remove(key);
                        }
                        json!({"valid":true,"summary":summary})
                    }
                    Err(error) if error.0["code"] != "SERVICE_UNAVAILABLE" => {
                        json!({"valid":false,"issues":[error.0]})
                    }
                    Err(error) => return Err(error),
                };
                let (id, expires_at) =
                    operations::plan(&mut tx, principal, operation, payload, &review).await?;
                tx.commit().await?;
                Ok(json!({"plan_id":id,"expires_at":expires_at,"review":review}))
            }
            Mode::Commit => {
                let key = execution
                    .idempotency_key
                    .clone()
                    .ok_or("Commit requires idempotency_key")?;
                let (mut tx, cached) =
                    operations::begin(app, principal, operation, &key, &payload).await?;
                if let Some(result) = cached {
                    tx.commit().await?;
                    return Ok(result);
                }
                let document = if let Some(id) = plan_id {
                    let payload = operations::consume(&mut tx, principal, operation, id).await?;
                    self.apply_plan(payload)?
                } else {
                    self
                };
                let result = document
                    .write(&mut tx, principal.actor, false, include_item_refs)
                    .await?;
                operations::finish(tx, principal, operation, &key, result).await
            }
        }
    }
}
