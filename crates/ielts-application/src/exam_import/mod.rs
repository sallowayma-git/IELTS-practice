//! PDF import: page text and page images -> the configured model -> authored
//! drafts. Page content only ever goes into the model request; never log it.
//! The prompts and examples come from PDF2Test's cloud-direct converter.

use std::collections::BTreeSet;

use ielts_domain::authored::{AuthoredActivity, AuthoredPaper};
use serde::{Deserialize, Serialize};

use crate::{ApplicationError, LanguageModel};

mod answers;
mod content;
mod join;
mod map;
mod pages;
mod request;
#[cfg(test)]
mod tests;

const MAX_PAGES: usize = 60;
const MAX_PAGE_TEXT: usize = 60_000;
const MAX_TOTAL_TEXT: usize = 600_000;
const MAX_IMAGE: usize = 4_000_000;
const MAX_TOTAL_IMAGES: usize = 32_000_000;
pub(crate) const JPEG_PREFIX: &str = "data:image/jpeg;base64,";

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPage {
    pub number: u32,
    #[serde(default)]
    pub text: String,
    /// JPEG data URL.
    #[serde(default)]
    pub image: Option<String>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportInput {
    pub import_id: String,
    pub activity: AuthoredActivity,
    pub file_name: String,
    pub pages: Vec<ImportPage>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ImportStage {
    Reading,
    Recognising,
    Saving,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct ImportProgress {
    pub stage: ImportStage,
    pub done: u32,
    pub total: u32,
}

/// Everything here arrives over IPC.
pub fn validate(input: &ImportInput) -> Result<(), ApplicationError> {
    let id = &input.import_id;
    let id_ok = (1..=64).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if !id_ok || input.file_name.chars().count() > 255 {
        return Err(invalid("invalid import id or file name"));
    }
    if input.pages.len() > MAX_PAGES {
        return Err(failure("import.too_many_pages", "The PDF has more than 60 pages."));
    }
    validate_pages(&input.pages)?;
    let empty = |page: &ImportPage| page.text.trim().is_empty() && page.image.is_none();
    if input.pages.iter().all(empty) {
        return Err(failure("import.unreadable", "No page has text or a picture."));
    }
    Ok(())
}

fn validate_pages(pages: &[ImportPage]) -> Result<(), ApplicationError> {
    let mut numbers = BTreeSet::new();
    let (mut text, mut images) = (0, 0);
    for page in pages {
        if page.number == 0 || page.number > 10_000 || !numbers.insert(page.number) {
            return Err(invalid("invalid page number"));
        }
        if page.text.len() > MAX_PAGE_TEXT {
            return Err(failure("import.too_large", "A page holds too much text."));
        }
        text += page.text.len();
        if let Some(image) = &page.image {
            if !is_jpeg_data_url(image) {
                return Err(invalid("page images must be JPEG data URLs"));
            }
            if image.len() > MAX_IMAGE {
                return Err(failure("import.too_large", "A page picture is too large."));
            }
            images += image.len();
        }
    }
    if text > MAX_TOTAL_TEXT || images > MAX_TOTAL_IMAGES {
        return Err(failure("import.too_large", "The PDF is too large to import."));
    }
    Ok(())
}

fn is_jpeg_data_url(value: &str) -> bool {
    value.strip_prefix(JPEG_PREFIX).is_some_and(|data| {
        !data.is_empty()
            && data.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
    })
}

/// Asks the model and maps its reply. `progress` gets (parts done, parts).
pub async fn recognise(
    model: &dyn LanguageModel,
    input: &ImportInput,
    progress: &mut (dyn FnMut(u32, u32) + Send),
) -> Result<Vec<AuthoredPaper>, ApplicationError> {
    validate(input)?;
    if input.activity == AuthoredActivity::Listening && pages::holds_several_tests(&input.pages) {
        return Err(failure(
            "import.several_tests",
            "This PDF holds more than one listening test. Import one test at a time.",
        ));
    }
    let scopes = request::Session::new(model, input, progress).convert().await?;
    let papers = map::papers(&scopes, input);
    if papers.is_empty() {
        return Err(nothing_found());
    }
    Ok(papers)
}

fn failure(code: &str, message: &str) -> ApplicationError {
    ApplicationError::new(code, message, false)
}

fn invalid(message: &str) -> ApplicationError {
    failure("import.invalid_input", message)
}

fn nothing_found() -> ApplicationError {
    failure("import.nothing_found", "No paper could be recognised in this PDF.")
}
