use super::*;
use self_tests::{
    GradeInput, GradeStatus, ResponseAnswer, ResponseValue, SelfTestItem, SelfTestItemInput,
};
use std::collections::BTreeMap;
use writes::ItemRef;

#[derive(Deserialize, JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
#[schemars(inline)]
enum Source {
    PaperRevision {
        paper_revision_id: Uuid,
    },
    Paper {
        paper_id: Uuid,
    },
    Assignment {
        assignment_id: Uuid,
    },
    Questions {
        course_id: Uuid,
        question_revision_ids: Vec<Uuid>,
    },
    Filter {
        course_id: Uuid,
        #[serde(default)]
        tags: Vec<String>,
        #[serde(default)]
        question_types: Vec<question_bank::QuestionType>,
        #[schemars(range(min = 1, max = 100))]
        count: usize,
    },
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Create {
    from: Source,
    name: String,
    /// Shuffle once when the test is created. Defaults to true.
    shuffle_options: Option<bool>,
    /// Supply a key when retrying must not create a second test.
    idempotency_key: Option<String>,
}

pub(super) async fn create(
    app: &App,
    principal: auth::Principal,
    input: Create,
    raw: Value,
) -> ToolResult {
    let actor = principal.actor;
    let (mut tx, previous) = match &input.idempotency_key {
        Some(key) => operations::begin(app, principal, "create_self_test", key, &raw).await?,
        None => (begin_write(app, actor).await?, None),
    };
    if let Some(receipt) = previous {
        let id = records::parse(receipt["self_test_id"].clone())?;
        self_tests::load(&mut tx, actor.require()?, id, false).await?;
        let items = self_tests::items(&mut tx, id).await?;
        self_tests::questions(&mut tx, actor, &items).await?;
        tx.commit().await?;
        return Ok(receipt);
    }
    let (source_items, mut body, requested, course_id) = match input.from {
        Source::PaperRevision { paper_revision_id } => {
            let paper = paper(&mut tx, actor, "paper_revision", paper_revision_id).await?;
            (paper.items, Some(paper.body), None, paper.course_id)
        }
        Source::Paper { paper_id } => {
            let paper = paper(&mut tx, actor, "paper", paper_id).await?;
            (paper.items, Some(paper.body), None, paper.course_id)
        }
        Source::Assignment { assignment_id } => {
            let assignment = assignments::detail(&mut tx, actor, assignment_id).await?;
            (
                records::parse(assignment["items"].clone())?,
                Some(records::parse(assignment["body"].clone())?),
                None,
                records::parse(assignment["course_id"].clone())?,
            )
        }
        Source::Questions {
            course_id,
            question_revision_ids,
        } => {
            bounded(question_revision_ids.len(), 500)?;
            (question_items(question_revision_ids), None, None, course_id)
        }
        Source::Filter {
            course_id,
            tags,
            question_types,
            count,
        } => {
            bounded(count, 100)?;
            require(tags.len() <= 30, "Use at most 30 tag filters")?;
            courses::read(&mut tx, course_id).await?;
            let revisions = question_bank::sample(
                &mut tx,
                actor,
                Some(course_id),
                &tags,
                &question_types,
                count,
            )
            .await?;
            (question_items(revisions), None, Some(count), course_id)
        }
    };
    require(
        source_items.len() <= 500,
        "A self-test supports at most 500 source items",
    )?;
    let ids: Vec<_> = source_items
        .iter()
        .filter_map(|item| item.question_revision_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let questions: HashMap<_, QuestionNode> =
        versions::visible_question_contents(&mut tx, actor, &ids)
            .await?
            .into_iter()
            .map(|(id, value)| Ok((id, records::parse(value)?)))
            .collect::<Result<_>>()?;
    let mut excluded = BTreeMap::new();
    if let Some(requested) = requested
        && requested > source_items.len()
    {
        excluded.insert("insufficient_matches", requested - source_items.len());
    }
    let mut items = Vec::new();
    let mut source_layouts = HashMap::new();
    let shuffle = input.shuffle_options.unwrap_or(true);
    for (index, item) in source_items.into_iter().enumerate() {
        let question = item.question_revision_id.and_then(|id| questions.get(&id));
        let reason = match (item.question_revision_id, question) {
            (None, _) => Some("missing"),
            (_, None) => Some("unavailable"),
            (_, Some(root)) if !root.nodes().iter().any(|node| node.atomic().is_some()) => {
                Some("not_answerable")
            }
            _ => None,
        };
        if let Some(reason) = reason {
            *excluded.entry(reason).or_default() += 1;
            continue;
        }
        let score = item
            .effective_score(question)
            .0
            .map(|score| score.to_string());
        let source_id = body.as_ref().map(|_| item.id);
        if let Some(id) = source_id.filter(|_| !shuffle) {
            source_layouts.insert(id, item.option_layouts);
        }
        items.push(SelfTestItemInput {
            id: source_id,
            number: Some(item.number.unwrap_or_else(|| (index + 1).to_string())),
            question_revision_id: item.question_revision_id.expect("validated item"),
            score,
            node_scores: item.node_scores,
        });
    }
    if let Some(body) = &mut body {
        retain_paper_items(body, &items.iter().filter_map(|item| item.id).collect());
    }
    if items.is_empty() {
        return Err(ToolError::new(
            "NO_ANSWERABLE_QUESTIONS",
            "Choose a source with readable, answerable questions",
        )
        .at("excluded", excluded));
    }
    let included = items.len();
    let test = self_tests::create_in(
        &mut tx,
        actor,
        self_tests::SelfTestInput {
            name: input.name,
            course_id,
            body,
            shuffle_options: shuffle,
            items,
        },
        source_layouts,
    )
    .await?;
    let id = test.id();
    let receipt = json!({
        "self_test_id":id, "course_id":course_id, "ref":format!("self_test:{id}"),
        "resource_uri":format!("exam://self-tests/{id}"),
        "included":included,"excluded_count":excluded.values().sum::<usize>(),"excluded":excluded,
    });
    if let Some(key) = input.idempotency_key {
        operations::finish(tx, principal, "create_self_test", &key, receipt).await
    } else {
        tx.commit().await?;
        Ok(receipt)
    }
}

fn question_items(revisions: Vec<Uuid>) -> Vec<PaperItem> {
    revisions
        .into_iter()
        .map(|revision| PaperItem {
            id: Uuid::nil(),
            number: None,
            question_revision_id: Some(revision),
            score: None,
            node_scores: Vec::new(),
            option_layouts: Vec::new(),
            notes: None,
        })
        .collect()
}

async fn paper(db: &mut PgConnection, actor: Actor, kind: &str, id: Uuid) -> Result<PaperContent> {
    let revision = archive::revision_for(db, actor, kind, id).await?;
    records::parse(revision.snapshot())
}

fn item<'a>(
    items: &'a [SelfTestItem],
    reference: &ItemRef,
) -> std::result::Result<&'a SelfTestItem, ToolError> {
    writes::find_item(
        items,
        reference,
        |item| item.id,
        |item| item.number.as_deref(),
    )
}

#[derive(Deserialize, JsonSchema)]
#[serde(untagged)]
enum AnswerValue {
    Text(String),
    Boolean(bool),
    Strings(Vec<String>),
    Blanks(BTreeMap<String, String>),
    Null(()),
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct AnswerEdit {
    item: ItemRef,
    /// Dotted one-based subquestion path or node UUID. Defaults to root.
    node: Option<String>,
    /// Displayed choice letter(s), boolean, text, numbered blanks, or null to clear.
    answer: AnswerValue,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Mark {
    item: ItemRef,
    marked: bool,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct AnswerBatch {
    self_test_id: Uuid,
    #[serde(default)]
    #[schemars(length(max = 500))]
    answers: Vec<AnswerEdit>,
    #[serde(default)]
    #[schemars(length(max = 500))]
    marks: Vec<Mark>,
    #[serde(default)]
    submit: bool,
}

fn resolve_answer(
    input: AnswerValue,
    node: &QuestionNode,
    item: &SelfTestItem,
    atomic: &AtomicQuestion,
) -> Result<ResponseValue> {
    let options = documents::displayed_options(node, &item.option_layouts);
    let choice = |label: String| documents::displayed_option(&options, &label);
    match (&atomic.response, input) {
        (ResponseType::SingleChoice { .. }, AnswerValue::Text(value)) => {
            Ok(ResponseValue::Text(choice(value)?.to_string()))
        }
        (ResponseType::MultipleChoice { .. }, AnswerValue::Strings(values)) => Ok(
            ResponseValue::Options(values.into_iter().map(choice).collect::<Result<_>>()?),
        ),
        (ResponseType::TrueFalse {}, AnswerValue::Boolean(value)) => {
            Ok(ResponseValue::TrueFalse(value))
        }
        (ResponseType::FillBlank, AnswerValue::Blanks(values)) => Ok(ResponseValue::Blanks(values)),
        (ResponseType::FillBlank, AnswerValue::Strings(values)) => Ok(ResponseValue::Blanks(
            values
                .into_iter()
                .enumerate()
                .map(|(index, value)| ((index + 1).to_string(), value))
                .collect(),
        )),
        (ResponseType::Subjective, AnswerValue::Text(value)) => Ok(ResponseValue::Text(value)),
        _ => Err("Answer representation does not match this question type".into()),
    }
}

pub(super) async fn answer(app: &App, actor: Actor, input: AnswerBatch) -> ToolResult {
    let editing = !input.answers.is_empty() || !input.marks.is_empty();
    require(
        editing || input.submit,
        "Provide answers, marks, or submit=true",
    )?;
    require(
        input.answers.len() <= 500 && input.marks.len() <= 500,
        "Batch exceeds 500 answers or marks",
    )?;
    let mut tx = begin_write(app, actor).await?;
    let mut test = self_tests::load(&mut tx, actor.require()?, input.self_test_id, true).await?;
    if editing {
        if test.submitted_at.is_some() {
            return Err(self_tests::SUBMITTED.into());
        }
        let items = self_tests::items(&mut tx, test.id).await?;
        let targets = input
            .answers
            .iter()
            .enumerate()
            .map(|(index, edit)| {
                item(&items, &edit.item).map_err(|error| error.at("answer_index", index + 1))
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let questions = self_tests::questions_for(
            &mut tx,
            actor,
            targets
                .iter()
                .map(|item| item.question_revision_id)
                .collect(),
        )
        .await?;
        let mut seen = HashSet::new();
        for (index, (edit, item)) in input.answers.into_iter().zip(targets).enumerate() {
            let result = (|| -> Result<()> {
                let node = documents::node_at(
                    &questions[&item.question_revision_id],
                    edit.node.as_deref(),
                )?;
                let atomic = node
                    .atomic()
                    .ok_or("Answers must target an atomic question node")?;
                require(seen.insert((item.id, node.id)), "Duplicate answer target")?;
                let answer = match edit.answer {
                    AnswerValue::Null(()) => None,
                    value => Some(resolve_answer(value, node, item, atomic)?),
                };
                self_tests::apply_answer(
                    &mut test,
                    atomic,
                    ResponseAnswer {
                        item_id: item.id,
                        question_node_id: node.id,
                        answer,
                    },
                )
            })();
            result.map_err(|error| ToolError::from(error).at("answer_index", index + 1))?;
        }
        let mut seen = HashSet::new();
        for (index, mark) in input.marks.into_iter().enumerate() {
            let id = item(&items, &mark.item)
                .map_err(|error| error.at("mark_index", index + 1))?
                .id;
            require(seen.insert(id), "Duplicate mark target")?;
            if mark.marked {
                if !test.marked_item_ids.contains(&id) {
                    test.marked_item_ids.push(id);
                }
            } else {
                test.marked_item_ids.retain(|item_id| *item_id != id);
            }
        }
        self_tests::store_work(&mut tx, &test).await?;
    }
    if input.submit {
        self_tests::submit_in(&mut tx, actor, &mut test).await?;
    }
    tx.commit().await?;
    let pending = test
        .grades
        .0
        .iter()
        .filter(|grade| grade.status == GradeStatus::Pending)
        .count();
    Ok(
        json!({"self_test_id":test.id,"submitted_at":test.submitted_at,
        "answered_nodes":test.answers.0.len(),"marked_items":test.marked_item_ids.len(),"pending":pending}),
    )
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct GradeEdit {
    item: ItemRef,
    /// Dotted one-based subquestion path or node UUID. Defaults to root.
    node: Option<String>,
    #[schemars(range(max = 100))]
    score: u8,
    /// May be omitted for fill-in-the-blank questions.
    feedback: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Grade {
    Pending {
        self_test_id: Uuid,
        #[schemars(range(min = 1, max = 50))]
        limit: Option<usize>,
        /// Number of pending nodes to skip. Restart at zero after grading changes the list.
        offset: Option<usize>,
    },
    Submit {
        self_test_id: Uuid,
        #[schemars(length(min = 1, max = 500))]
        grades: Vec<GradeEdit>,
    },
}

pub(super) async fn grade(app: &App, actor: Actor, input: Grade) -> ToolResult {
    match input {
        Grade::Pending {
            self_test_id,
            limit,
            offset,
        } => {
            pending(
                app,
                actor,
                self_test_id,
                limit.unwrap_or(10),
                offset.unwrap_or_default(),
            )
            .await
        }
        Grade::Submit {
            self_test_id,
            grades,
        } => {
            bounded(grades.len(), 500)?;
            let mut tx = begin_write(app, actor).await?;
            let mut test = self_tests::load(&mut tx, actor.require()?, self_test_id, true).await?;
            if test.submitted_at.is_none() {
                return Err(self_tests::NOT_SUBMITTED.into());
            }
            let items = self_tests::items(&mut tx, test.id).await?;
            let targets = grades
                .iter()
                .enumerate()
                .map(|(index, grade)| {
                    item(&items, &grade.item).map_err(|error| error.at("grade_index", index + 1))
                })
                .collect::<std::result::Result<Vec<_>, _>>()?;
            let questions = self_tests::questions_for(
                &mut tx,
                actor,
                targets
                    .iter()
                    .map(|item| item.question_revision_id)
                    .collect(),
            )
            .await?;
            let mut seen = HashSet::new();
            let graded = grades.len();
            for (index, (edit, item)) in grades.into_iter().zip(targets).enumerate() {
                let result = (|| -> Result<()> {
                    let node = documents::node_at(
                        &questions[&item.question_revision_id],
                        edit.node.as_deref(),
                    )?;
                    let atomic = node.atomic().ok_or("Invalid grading target")?;
                    require(seen.insert((item.id, node.id)), "Duplicate grading target")?;
                    self_tests::apply_grade(
                        &mut test,
                        GradeInput {
                            item_id: item.id,
                            question_node_id: node.id,
                            score: edit.score,
                            feedback: edit.feedback,
                        },
                        matches!(atomic.response, ResponseType::FillBlank),
                    )?;
                    Ok(())
                })();
                result.map_err(|error| ToolError::from(error).at("grade_index", index + 1))?;
            }
            self_tests::store_grades(&mut tx, &test).await?;
            tx.commit().await?;
            let remaining = test
                .grades
                .0
                .iter()
                .filter(|grade| grade.status == GradeStatus::Pending)
                .count();
            Ok(json!({"self_test_id":test.id,"graded":graded,"pending":remaining}))
        }
    }
}

fn node_context(root: &QuestionNode, id: Uuid) -> Option<(Vec<&str>, &QuestionNode)> {
    if root.id == id {
        return Some((Vec::new(), root));
    }
    let Some(QuestionContent::Composite(composite)) = &root.content else {
        return None;
    };
    let (mut stems, node) = composite
        .subquestions
        .iter()
        .find_map(|child| node_context(&child.node, id))?;
    if let Some(stem) = &composite.stem {
        stems.insert(0, stem);
    }
    Some((stems, node))
}

async fn pending(app: &App, actor: Actor, id: Uuid, limit: usize, offset: usize) -> ToolResult {
    bounded(limit, 50)?;
    let mut tx = archive::read_transaction(app).await?;
    let test = self_tests::load(&mut tx, actor.require()?, id, false).await?;
    if test.submitted_at.is_none() {
        return Err(self_tests::NOT_SUBMITTED.into());
    }
    let mut grades = test
        .grades
        .0
        .iter()
        .filter(|grade| grade.status == GradeStatus::Pending)
        .skip(offset);
    let page: Vec<_> = grades.by_ref().take(limit).collect();
    let next_offset = grades.next().map(|_| offset.saturating_add(limit));
    let items = self_tests::items(&mut tx, id).await?;
    let by_id: HashMap<_, _> = items
        .iter()
        .enumerate()
        .map(|(position, item)| (item.id, (position + 1, item)))
        .collect();
    let targets = page
        .iter()
        .map(|grade| {
            by_id
                .get(&grade.item_id)
                .copied()
                .ok_or("Invalid grading target")
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let questions = self_tests::questions_for(
        &mut tx,
        actor,
        targets
            .iter()
            .map(|(_, item)| item.question_revision_id)
            .collect(),
    )
    .await?;
    let references = self_tests::grading_references(
        &mut tx,
        actor,
        page.iter()
            .flat_map(|grade| grade.reference_revision_ids.iter().copied()),
    )
    .await?;
    let answers: HashMap<_, _> = test
        .answers
        .0
        .iter()
        .map(|answer| ((answer.item_id, answer.question_node_id), &answer.answer))
        .collect();
    let mut entries = Vec::new();
    for (grade, (position, item)) in page.into_iter().zip(targets) {
        let (stems, node) = node_context(
            &questions[&item.question_revision_id],
            grade.question_node_id,
        )
        .ok_or("Invalid grading node")?;
        let answer = answers.get(&(item.id, node.id));
        let points = if item.score.is_some() && questions[&item.question_revision_id].id == node.id
        {
            item.score.clone()
        } else {
            item.node_scores
                .iter()
                .find(|score| score.question_node_id == node.id)
                .map(|score| score.score.to_string())
        };
        entries.push(json!({"item_id":item.id,"position":position,"number":item.number,
            "question_node_id":node.id,"question":node,"context_stems":stems,
            "option_order":documents::displayed_options(node, &item.option_layouts),
            "answer":answer,"points":points,"pending_reason":grade.pending_reason,
            "reference_revision_ids":grade.reference_revision_ids.iter().filter(|id| references.contains_key(*id)).collect::<Vec<_>>()}));
    }
    Ok(
        json!({"self_test_id":id,"pending":entries,"references":references,"next_offset":next_offset}),
    )
}
