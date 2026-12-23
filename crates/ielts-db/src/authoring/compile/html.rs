//! The only place markup is made. Learner text passes through [`escape`] or
//! [`inline`]; nothing else from the paper reaches the HTML.

use std::collections::{HashMap, HashSet};

use ielts_domain::authored::{AuthoredPaper, Block, PaperOption, Paragraph, Question, TaskGroup};

use super::{blanks, choices, control, is_blank, numbering, shape, Control, Shape};

pub(super) struct Page<'a> {
    pub(super) paper: &'a AuthoredPaper,
    numbers: HashMap<&'a str, u32>,
}

impl<'a> Page<'a> {
    pub(super) fn new(paper: &'a AuthoredPaper) -> Self {
        Page { paper, numbers: numbering(paper) }
    }

    pub(super) fn number(&self, question_id: &str) -> u32 {
        self.numbers.get(question_id).copied().unwrap_or_default()
    }

    fn control(&self, group: &TaskGroup, question: &Question) -> Control {
        control(self.paper.activity, group, question)
    }

    fn blank(&self, group: &TaskGroup, question: &Question) -> String {
        let n = self.number(&question.id);
        let field = match self.control(group, question) {
            Control::Drop => {
                format!(r#"<span class="drop-target-summary" data-question="q{n}"></span>"#)
            }
            Control::Select => select(n, &group.options),
            _ => text_input(n),
        };
        format!("<strong>{n}</strong> {field}")
    }

    /// Inline markup with this group's blanks turned into controls.
    fn text(&self, group: &TaskGroup, text: &str) -> String {
        inline(text, &|id| {
            group
                .questions
                .iter()
                .find(|question| question.id == id)
                .map(|question| self.blank(group, question))
        })
    }

    pub(super) fn lead(&self, group: &TaskGroup, ids: &[String], with_intro: bool) -> String {
        let first = ids.first().map_or("", |id| &id[1..]);
        let mut html = match ids.len() {
            0 | 1 => format!("<h4>Questions {first}</h4>"),
            _ => format!("<h4>Questions {first}–{}</h4>", &ids[ids.len() - 1][1..]),
        };
        if with_intro {
            html.push_str(&lines(&group.instructions));
        }
        html
    }

    pub(super) fn body(&self, group: &TaskGroup, questions: &[Question], with_intro: bool) -> String {
        let content: &[Block] = if with_intro { &group.content } else { &[] };
        let placed: HashSet<&str> = content.iter().flat_map(block_texts).flat_map(blanks).collect();
        let mut html: String = content.iter().map(|block| self.block(group, block)).collect();
        let loose = questions.iter().filter(|q| !placed.contains(q.id.as_str()));
        match shape(group.task_type) {
            Shape::Judgement(words) => loose.for_each(|q| html.push_str(&self.judgement(q, words))),
            Shape::Single => loose.for_each(|q| html.push_str(&self.single(group, q))),
            Shape::Multiple => loose.for_each(|q| html.push_str(&self.multiple(group, q))),
            // The answer boxes sit in the passage.
            Shape::Headings => html.push_str(&pool(group)),
            Shape::Matching | Shape::Gap => {
                html.push_str(&self.gaps(group, loose.collect()));
                // Learner quotes are escaped, so only a drop target matches.
                if html.contains(r#"data-question=""#) {
                    html.push_str(&pool(group));
                }
            }
        }
        html
    }

    /// Questions of a gap or matching group that are not blanks in its content,
    /// in their own order. Neighbouring table rows share one table.
    fn gaps(&self, group: &TaskGroup, loose: Vec<&Question>) -> String {
        let listed = group
            .questions
            .iter()
            .any(|q| matches!(self.control(group, q), Control::Select | Control::Table));
        let mut html = if listed { option_list(&group.options) } else { String::new() };
        let tabled = |q: &Question| self.control(group, q) == Control::Table;
        for run in loose.chunk_by(|a, b| tabled(a) && tabled(b)) {
            html.push_str(&if tabled(run[0]) {
                self.table(group, run)
            } else {
                self.item(group, run[0])
            });
        }
        html
    }

    fn item(&self, group: &TaskGroup, question: &Question) -> String {
        let n = self.number(&question.id);
        let prompt = self.text(group, &question.prompt);
        // A blank in the prompt brings its own number and control.
        if is_blank(group, question) {
            return format!(
                r#"<div class="question-item" id="q{n}-anchor"><p>{prompt}</p></div>"#
            );
        }
        if self.control(group, question) == Control::Drop {
            return format!(
                r#"<div class="match-question-item" id="q{n}-anchor"><p><strong>{n}</strong> {prompt}</p><div class="match-dropzone" data-question="q{n}"></div></div>"#
            );
        }
        format!(
            r#"<div class="question-item" id="q{n}-anchor"><p><strong>{n}</strong> {prompt} {}</p></div>"#,
            text_input(n)
        )
    }

    fn table(&self, group: &TaskGroup, questions: &[&Question]) -> String {
        let head: String = group
            .options
            .iter()
            .map(|option| format!("<th>{}</th>", escape(option.label.trim())))
            .collect();
        let rows: String = questions
            .iter()
            .map(|question| {
                let n = self.number(&question.id);
                let cells: String = group
                    .options
                    .iter()
                    .map(|option| {
                        let value = escape(option.label.trim());
                        format!(
                            r#"<td><input type="radio" name="q{n}" value="{value}" aria-label="Question {n}: {value}"></td>"#
                        )
                    })
                    .collect();
                let prompt = self.text(group, &question.prompt);
                format!("<tr><td><strong>{n}</strong> {prompt}</td>{cells}</tr>")
            })
            .collect();
        format!(
            r#"<div style="overflow-x: auto;"><table class="matching-table"><thead><tr><th></th>{head}</tr></thead><tbody>{rows}</tbody></table></div>"#
        )
    }

    fn judgement(&self, question: &Question, words: &[&str]) -> String {
        let n = self.number(&question.id);
        let radios: String = words
            .iter()
            .map(|word| {
                format!(r#"<label><input type="radio" name="q{n}" value="{word}">{word}</label>"#)
            })
            .collect();
        format!(
            r#"<div class="tfng-item" id="q{n}-anchor"><p><strong>{n}</strong> {}</p><div class="tfng-options">{radios}</div></div>"#,
            inline(&question.prompt, &|_| None)
        )
    }

    fn single(&self, group: &TaskGroup, question: &Question) -> String {
        let n = self.number(&question.id);
        let radios: String = choices(group, question)
            .iter()
            .map(|option| {
                let value = escape(option.label.trim());
                format!(
                    r#"<label><input type="radio" name="q{n}" value="{value}">{}</label>"#,
                    option_text(option, ".")
                )
            })
            .collect();
        format!(
            r#"<div class="question-item" id="q{n}-anchor"><p><strong>{n}</strong> {}</p><div class="radio-options">{radios}</div></div>"#,
            inline(&question.prompt, &|_| None)
        )
    }

    fn multiple(&self, group: &TaskGroup, question: &Question) -> String {
        let first = self.number(&question.id);
        let points = question.points;
        let name = super::question_ids(first, points).join("-");
        let label = match points {
            1 => first.to_string(),
            _ => format!("{first}–{}", first + points - 1),
        };
        let boxes: String = choices(group, question)
            .iter()
            .map(|option| {
                let value = escape(option.label.trim());
                format!(
                    r#"<label><input type="checkbox" name="{name}" value="{value}" data-max-selections="{points}">{}</label>"#,
                    option_text(option, ".")
                )
            })
            .collect();
        format!(
            r#"<div class="question-item" id="q{first}-anchor"><p><strong>{label}</strong> {}</p><div class="checkbox-options">{boxes}</div></div>"#,
            inline(&question.prompt, &|_| None)
        )
    }

    fn block(&self, group: &TaskGroup, block: &Block) -> String {
        let text = |value: &str| self.text(group, value);
        match block {
            Block::Text { text: value } => value
                .lines()
                .filter(|line| !line.trim().is_empty())
                .map(|line| format!("<p>{}</p>", text(line)))
                .collect(),
            Block::Heading { text: value } => format!("<h5>{}</h5>", text(value)),
            Block::List { items } => {
                let items: String = items.iter().map(|i| format!("<li>{}</li>", text(i))).collect();
                format!("<ul>{items}</ul>")
            }
            Block::Table { rows, header } => {
                let row = |cells: &Vec<String>, tag: &str| {
                    let cells: String = cells
                        .iter()
                        .map(|cell| format!("<{tag}>{}</{tag}>", text(cell)))
                        .collect();
                    format!("<tr>{cells}</tr>")
                };
                let split = usize::from(*header && !rows.is_empty());
                let head: String = rows[..split].iter().map(|cells| row(cells, "th")).collect();
                let body: String = rows[split..].iter().map(|cells| row(cells, "td")).collect();
                format!(
                    r#"<div style="overflow-x: auto;"><table class="completion-table"><thead>{head}</thead><tbody>{body}</tbody></table></div>"#
                )
            }
            Block::Flow { steps } => {
                let nodes: Vec<String> = steps
                    .iter()
                    .map(|step| format!(r#"<div class="flow-node">{}</div>"#, text(step)))
                    .collect();
                format!(
                    r#"<div class="flow-chart">{}</div>"#,
                    nodes.join(r#"<div class="flow-arrow">↓</div>"#)
                )
            }
            Block::Image { image_id, alt } => format!(
                r#"<div class="diagram-image-wrapper">{}</div>"#,
                self.image(image_id, alt)
            ),
        }
    }

    fn image(&self, image_id: &str, alt: &str) -> String {
        self.paper.images.get(image_id).map_or_else(String::new, |source| {
            format!(
                r#"<img src="{}" alt="{}" style="max-width: 100%; height: auto;">"#,
                escape(source),
                escape(alt)
            )
        })
    }

    pub(super) fn passage(&self) -> String {
        let paragraphs: String = self
            .paper
            .passage
            .iter()
            .flat_map(|passage| &passage.paragraphs)
            .map(|paragraph| self.paragraph(paragraph))
            .collect();
        format!("<h3>{}</h3>{paragraphs}", escape(self.paper.title.trim()))
    }

    fn paragraph(&self, paragraph: &Paragraph) -> String {
        let label = escape(paragraph.label.as_deref().unwrap_or("").trim());
        // A heading question's marker places the answer box; it is not text.
        let text = inline(&paragraph.text, &|id| {
            self.numbers.contains_key(id).then(String::new)
        });
        let text = text.trim().replace('\n', "<br>");
        let mut html = String::new();
        if !label.is_empty() {
            html = format!("<p><strong>{label}</strong> {text}</p>");
        } else if !text.is_empty() {
            html = format!("<p>{text}</p>");
        }
        if let Some(image_id) = &paragraph.image_id {
            html.push_str(&format!("<p>{}</p>", self.image(image_id, "")));
        }
        let Some(n) = blanks(&paragraph.text).find_map(|id| self.numbers.get(id)) else {
            return html;
        };
        format!(
            r#"<div class="paragraph-wrapper" id="q{n}-anchor"><div class="paragraph-dropzone dropzone" data-paragraph="{label}" data-question="q{n}"><span class="paragraph-label">Paragraph {label} (Q{n}):</span><div class="dropped-items"></div></div>{html}</div>"#
        )
    }
}

/// Every text of a block that may hold a blank.
pub(super) fn block_texts(block: &Block) -> Vec<&str> {
    match block {
        Block::Text { text } | Block::Heading { text } => vec![text],
        Block::List { items } => items.iter().map(String::as_str).collect(),
        Block::Table { rows, .. } => rows.iter().flatten().map(String::as_str).collect(),
        Block::Flow { steps } => steps.iter().map(String::as_str).collect(),
        Block::Image { .. } => Vec::new(),
    }
}

fn text_input(n: u32) -> String {
    format!(
        r#"<input type="text" class="blank" name="q{n}" autocomplete="off" aria-label="Question {n}">"#
    )
}

fn select(n: u32, options: &[PaperOption]) -> String {
    let choices: String = options
        .iter()
        .map(|option| {
            let value = escape(option.label.trim());
            let text = escape(option.text.trim());
            format!(r#"<option value="{value}">{value} {text}</option>"#)
        })
        .collect();
    format!(r#"<select name="q{n}" aria-label="Question {n}"><option value=""></option>{choices}</select>"#)
}

fn option_text(option: &PaperOption, separator: &str) -> String {
    let label = escape(option.label.trim());
    if option.text.trim().is_empty() {
        return label;
    }
    format!("{label}{separator} {}", inline(option.text.trim(), &|_| None))
}

/// The bank written out, for controls that only show the labels.
fn option_list(options: &[PaperOption]) -> String {
    if options.iter().all(|option| option.text.trim().is_empty()) {
        return String::new();
    }
    let items: String = options
        .iter()
        .map(|option| {
            format!(
                "<li><strong>{}</strong> {}</li>",
                escape(option.label.trim()),
                inline(option.text.trim(), &|_| None)
            )
        })
        .collect();
    format!(r#"<ul class="classification-options">{items}</ul>"#)
}

fn pool(group: &TaskGroup) -> String {
    let (class, attribute) = match shape(group.task_type) {
        Shape::Headings => ("headings-pool", "data-heading"),
        _ => ("options-pool", "data-option"),
    };
    let items: String = group
        .options
        .iter()
        .map(|option| {
            let value = escape(option.label.trim());
            format!(
                r#"<div class="drag-item" draggable="true" {attribute}="{value}">{}</div>"#,
                option_text(option, "")
            )
        })
        .collect();
    format!(r#"<div class="{class}"><div class="pool-items">{items}</div></div>"#)
}

fn lines(text: &str) -> String {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| format!("<p>{}</p>", inline(line, &|_| None)))
        .collect()
}

pub(super) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    text.chars().for_each(|c| push_escaped(&mut out, c));
    out
}

fn push_escaped(out: &mut String, c: char) {
    match c {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        '"' => out.push_str("&quot;"),
        '\'' => out.push_str("&#39;"),
        other => out.push(other),
    }
}

/// `**bold**`, `*italic*` and `[[id]]`; everything else is literal text.
/// `blank` returns the control for an id, or `None` to leave the marker as is.
pub(super) fn inline(text: &str, blank: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some((html, tail)) = marked(rest, blank) {
            out.push_str(&html);
            rest = tail;
        } else if let Some(tail) = rest.strip_prefix("**") {
            out.push_str("**");
            rest = tail;
        } else {
            push_escaped(&mut out, c);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

/// The markup `rest` starts with, and what follows it.
fn marked<'t>(rest: &'t str, blank: &dyn Fn(&str) -> Option<String>) -> Option<(String, &'t str)> {
    if let Some(body) = rest.strip_prefix("[[") {
        let end = body.find("]]")?;
        return blank(&body[..end]).map(|html| (html, &body[end + 2..]));
    }
    let (mark, tag) = if rest.starts_with("**") { ("**", "strong") } else { ("*", "em") };
    let body = rest.strip_prefix(mark)?;
    let end = body.find(mark)?;
    let inner = &body[..end];
    if inner.is_empty() || inner.trim() != inner {
        return None;
    }
    let html = format!("<{tag}>{}</{tag}>", inline(inner, blank));
    Some((html, &body[end + mark.len()..]))
}
