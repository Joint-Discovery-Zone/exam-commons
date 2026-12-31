use super::*;
use pulldown_cmark::{Event, Options, Parser, Tag};
use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::ops::Range;

pub type RuleResult<T = ()> = Result<T, &'static str>;

pub fn require(condition: bool, message: &'static str) -> RuleResult {
    condition.then_some(()).ok_or(message)
}

pub fn unique<T: Eq + Hash>(values: impl IntoIterator<Item = T>) -> bool {
    let mut seen = HashSet::new();
    values.into_iter().all(|value| seen.insert(value))
}

impl QuestionNode {
    pub fn nodes(&self) -> Vec<&Self> {
        let mut nodes = vec![self];
        if let Some(QuestionContent::Composite(composite)) = &self.content {
            for child in &composite.subquestions {
                nodes.extend(child.node.nodes());
            }
        }
        nodes
    }

    pub fn atomic(&self) -> Option<&AtomicQuestion> {
        match &self.content {
            Some(QuestionContent::Atomic(question)) => Some(question),
            _ => None,
        }
    }

    pub fn validate(&self) -> RuleResult {
        require(self.content.is_some(), "Question root must have content")?;
        let nodes = self.nodes();
        require(
            unique(nodes.iter().map(|node| node.id)),
            "Duplicate question node ID",
        )?;
        let mut options = HashSet::new();
        for node in nodes {
            match &node.content {
                Some(QuestionContent::Composite(composite)) => {
                    require(
                        !composite.subquestions.is_empty(),
                        "A composite question must have at least one subquestion",
                    )?;
                }
                Some(QuestionContent::Atomic(atomic)) => {
                    require(unique(&atomic.tag_ids), "Duplicate tag")?;
                    if let Some(choices) = atomic.response.options() {
                        require(
                            choices.iter().all(|choice| options.insert(choice.id)),
                            "Duplicate option ID",
                        )?;
                        require(
                            unique(choices.iter().filter_map(|choice| choice.label.as_deref())),
                            "Duplicate option label",
                        )?;
                    }
                }
                None => {}
            }
        }
        Ok(())
    }
}

pub fn blank_count(markdown: &str) -> usize {
    let flags = Options::ENABLE_MATH | Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH;
    let excluded: Vec<_> = Parser::new_ext(markdown, flags)
        .into_offset_iter()
        .filter_map(|(event, span)| {
            matches!(
                event,
                Event::Code(_)
                    | Event::InlineMath(_)
                    | Event::DisplayMath(_)
                    | Event::Html(_)
                    | Event::InlineHtml(_)
                    | Event::Start(Tag::CodeBlock(_) | Tag::Link { .. } | Tag::Image { .. })
            )
            .then_some(span)
        })
        .collect();
    let bytes = markdown.as_bytes();
    markdown
        .match_indices("___")
        .filter(|(index, _)| {
            let start = *index;
            if start.checked_sub(1).is_some_and(|i| bytes[i] == b'_')
                || bytes.get(start + 3) == Some(&b'_')
                || excluded
                    .iter()
                    .any(|span| span.start < start + 3 && span.end > start)
            {
                return false;
            }
            let escapes = bytes[..start]
                .iter()
                .rev()
                .take_while(|&&byte| byte == b'\\')
                .count();
            escapes % 2 == 0
        })
        .count()
}

impl SolutionContent {
    pub fn validate(&self, question: &AtomicQuestion) -> RuleResult {
        let Some(answer) = &self.answer else {
            return require(
                self.explanation
                    .as_ref()
                    .is_some_and(|text| !text.trim().is_empty()),
                "Provide an answer or explanation",
            );
        };
        let has_option = |id| {
            question
                .response
                .options()
                .is_some_and(|options| options.iter().any(|option| option.id == id))
        };
        match (&question.response, answer) {
            (ResponseType::SingleChoice { .. }, Answer::SingleChoice { correct_option_id }) => {
                require(
                    has_option(*correct_option_id),
                    "Answer references an unknown option",
                )
            }
            (
                ResponseType::MultipleChoice { .. },
                Answer::MultipleChoice { correct_option_ids },
            ) => require(
                !correct_option_ids.is_empty()
                    && unique(correct_option_ids)
                    && correct_option_ids.iter().copied().all(has_option),
                "Select one or more distinct valid options",
            ),
            (ResponseType::TrueFalse {}, Answer::TrueFalse { .. }) => Ok(()),
            (ResponseType::Subjective, Answer::Subjective { content }) => {
                require(!content.trim().is_empty(), "Answer content is empty")
            }
            (ResponseType::FillBlank, Answer::FillBlank { blanks }) => {
                let count = blank_count(question.stem.as_deref().unwrap_or_default());
                require(
                    count > 0 && blanks.len() <= count,
                    "Blank answers exceed the number of blanks",
                )?;
                require(
                    unique(blanks.iter().map(|answer| answer.index)),
                    "Duplicate blank index",
                )?;
                require(
                    blanks.iter().all(|answer| {
                        (1..=count).contains(&answer.index)
                            && !answer.accepted_answers.is_empty()
                            && answer
                                .accepted_answers
                                .iter()
                                .all(|text| !text.trim().is_empty())
                    }),
                    "Invalid blank answer",
                )
            }
            _ => Err("Answer type must match question type"),
        }
    }
}

const ITEM_PREFIX: &str = "::question{item=\"";
const ITEM_SUFFIX: &str = "\"}";

pub fn paper_item_references(body: &str) -> Vec<(Range<usize>, Uuid)> {
    let mut references = Vec::new();
    let mut depth = 0;
    let options = Options::ENABLE_GFM
        | Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_MATH;
    for (event, range) in Parser::new_ext(body, options).into_offset_iter() {
        match event {
            Event::Start(tag) => {
                if depth == 0 && matches!(tag, Tag::Paragraph) {
                    let source = &body[range.clone()];
                    if let Some(id) = source
                        .trim_end()
                        .strip_prefix(ITEM_PREFIX)
                        .and_then(|rest| rest.strip_suffix(ITEM_SUFFIX))
                        && id.len() == 36
                        && let Ok(uuid) = Uuid::parse_str(id)
                    {
                        let start = range.start + ITEM_PREFIX.len();
                        references.push((start..start + id.len(), uuid));
                    }
                }
                depth += 1;
            }
            Event::End(_) => depth -= 1,
            _ => {}
        }
    }
    references
}

/// Preserve Markdown while removing standalone placeholders for excluded items.
pub fn retain_paper_items(body: &mut String, ids: &HashSet<Uuid>) {
    for (range, id) in paper_item_references(body).into_iter().rev() {
        if !ids.contains(&id) {
            body.replace_range(
                range.start - ITEM_PREFIX.len()..range.end + ITEM_SUFFIX.len(),
                "",
            );
        }
    }
}

impl PaperContent {
    pub fn items(&self) -> impl Iterator<Item = &PaperItem> {
        self.items.iter()
    }

    pub fn prepare(&mut self) -> RuleResult {
        require(!self.name.trim().is_empty(), "Paper name is required")?;
        require(self.duration != Some(0), "Duration must be positive")?;
        require(
            self.items().next().is_some(),
            "A paper must have at least one item",
        )?;
        let references = paper_item_references(&self.body);
        require(
            unique(self.items().map(|item| item.id)),
            "Duplicate paper item ID",
        )?;
        let mut remaining: HashSet<_> = self.items().map(|item| item.id).collect();
        require(
            references.iter().all(|(_, id)| remaining.remove(id)),
            "Unknown or repeated item reference in paper body",
        )?;
        require(
            remaining.is_empty(),
            "Every paper item must appear in the body",
        )?;

        let mut items: HashMap<_, _> = self.items.drain(..).map(|item| (item.id, item)).collect();
        for (_, id) in &references {
            let mut item = items.remove(id).unwrap();
            item.id = Uuid::new_v4();
            self.items.push(item);
        }
        for ((range, _), item) in references.into_iter().zip(self.items.iter()).rev() {
            self.body.replace_range(range, &item.id.to_string());
        }
        Ok(())
    }
}

fn valid_paper_score(score: Decimal) -> bool {
    score >= Decimal::ZERO && score <= Decimal::from(u32::MAX) && score.scale() <= 12
}

impl NodeScore {
    pub fn validate_all(scores: &[Self], root: &QuestionNode) -> RuleResult {
        require(
            scores.iter().all(|score| valid_paper_score(score.score)),
            "Invalid score",
        )?;
        let nodes = root.nodes();
        require(
            unique(scores.iter().map(|score| score.question_node_id))
                && scores.iter().all(|score| {
                    nodes
                        .iter()
                        .skip(1)
                        .any(|node| node.id == score.question_node_id)
                }),
            "Node scores must refer to distinct non-root nodes",
        )
    }
}

impl OptionLayout {
    pub fn validate_all(layouts: &[Self], root: &QuestionNode) -> RuleResult {
        let nodes = root.nodes();
        require(
            unique(layouts.iter().map(|layout| layout.question_node_id)),
            "Duplicate option layout",
        )?;
        for layout in layouts {
            let options = nodes
                .iter()
                .find(|node| node.id == layout.question_node_id)
                .and_then(|node| node.atomic())
                .and_then(|atomic| atomic.response.options())
                .ok_or("Option layout must target a reorderable choice question")?;
            let expected: HashSet<_> = options.iter().map(|choice| choice.id).collect();
            let actual: HashSet<_> = layout
                .options
                .iter()
                .map(|choice| choice.option_id)
                .collect();
            require(
                actual == expected
                    && layout.options.len() == options.len()
                    && unique(
                        layout
                            .options
                            .iter()
                            .filter_map(|option| option.label.as_deref()),
                    ),
                "Invalid option permutation",
            )?;
        }
        Ok(())
    }
}

impl PaperItem {
    pub fn validate(&self, question: Option<&QuestionNode>) -> RuleResult {
        // Bound the accepted range to leave room for exact sums.
        require(self.score.is_none_or(valid_paper_score), "Invalid score")?;
        let Some(root) = question else {
            return require(
                self.node_scores.is_empty() && self.option_layouts.is_empty(),
                "Missing questions cannot have node data",
            );
        };
        NodeScore::validate_all(&self.node_scores, root)?;
        OptionLayout::validate_all(&self.option_layouts, root)
    }

    pub fn effective_score(&self, question: Option<&QuestionNode>) -> (Option<Decimal>, bool) {
        let scores = self
            .node_scores
            .iter()
            .map(|node| (node.question_node_id, node.score))
            .collect();
        question.map_or((self.score, false), |root| {
            score_node(root, self.score, &scores)
        })
    }
}

fn score_node(
    node: &QuestionNode,
    explicit: Option<Decimal>,
    scores: &HashMap<Uuid, Decimal>,
) -> (Option<Decimal>, bool) {
    let (mut inferred, mut conflict) = (None, false);
    if let Some(QuestionContent::Composite(composite)) = &node.content {
        let mut total = (!composite.subquestions.is_empty()).then_some(Decimal::ZERO);
        for child in &composite.subquestions {
            let (score, inconsistent) =
                score_node(&child.node, scores.get(&child.node.id).copied(), scores);
            total = total.zip(score).and_then(|(a, b)| a.checked_add(b));
            conflict |= inconsistent;
        }
        inferred = total;
    }
    conflict |= explicit.zip(inferred).is_some_and(|(a, b)| a != b);
    (explicit.or(inferred), conflict)
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PaperStatistics {
    pub item_count: usize,
    pub collected_question_count: usize,
    pub missing_question_count: usize,
    pub collection_ratio: Option<Decimal>,
    pub total_score: Option<Decimal>,
    pub known_score: Option<Decimal>,
    pub collected_score: Option<Decimal>,
    pub score_conflicts: Vec<Uuid>,
}

pub fn statistics<'a>(
    items: impl IntoIterator<Item = &'a PaperItem>,
    questions: &HashMap<Uuid, QuestionNode>,
) -> PaperStatistics {
    let (mut count, mut collected, mut scored) = (0, 0, 0);
    let (mut known_score, mut collected_score) = (None, None);
    let mut score_conflicts = Vec::new();
    for item in items {
        count += 1;
        let present = item.question_revision_id.is_some();
        collected += usize::from(present);
        let (score, conflict) =
            item.effective_score(item.question_revision_id.and_then(|id| questions.get(&id)));
        if let Some(score) = score {
            scored += 1;
            *known_score.get_or_insert(Decimal::ZERO) += score;
            if present {
                *collected_score.get_or_insert(Decimal::ZERO) += score;
            }
        }
        if conflict {
            score_conflicts.push(item.id);
        }
    }
    PaperStatistics {
        item_count: count,
        collected_question_count: collected,
        missing_question_count: count - collected,
        collection_ratio: (count > 0).then(|| Decimal::from(collected) / Decimal::from(count)),
        total_score: known_score.filter(|_| scored == count),
        known_score,
        collected_score,
        score_conflicts,
    }
}
