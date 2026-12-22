use crate::app::state::AppDb;
use super::{transport, vocabulary::{self, SourceBook, SourceChapter, Chapters, WordPage}};
use ielts_db::vocab::books;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use tauri::{AppHandle, State};
use tokio::sync::Mutex;

#[derive(Default)]
pub struct Account(pub(super) Mutex<Session>);

#[derive(Default)]
pub(super) struct Session {
    pub(super) owner: Option<String>,
    pub(super) directory: super::directory::Directory,
    books: HashMap<String, SourceBook>,
    chapters: HashMap<(String, String), (SourceChapter, u32)>,
    pub(super) reader: super::reader::ReaderSession,
    pub(super) training: Option<super::training::Training>,
    pub(super) article: super::article::ArticleSession,
    pub(super) reading: super::reading::ReadingSession,
    pub(super) listening: super::listening::ListeningSession,
    pub(super) writing: super::writing::WritingSession,
    pub(super) synonym: super::synonym::SynonymSession,
    pub(super) speaking: super::speaking::SpeakingSession,
}

impl Session {
    pub(super) fn reset(&mut self) {
        *self = Self::default();
        ielts_db::transient_assets::clear_provider("idictation");
    }

    fn accept_owner(&mut self, owner: String) -> Result<(), String> {
        if self.owner.as_ref().is_some_and(|previous| previous != &owner) {
            self.reset();
            return Err("爱听写账号已改变，请重新连接后加载词书".into());
        }
        self.owner = Some(owner);
        Ok(())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionStatus {
    connected: bool,
    member_status: String,
}

pub(super) async fn verify(app: &AppHandle, session: &mut Session) -> Result<ConnectionStatus, String> {
    verify_account(app, session, false).await
}

/// Only for material reads. Saves, submissions, recovery and result checks
/// always use verify(), even if the page just returned an account response.
pub(super) async fn verify_source(app: &AppHandle, session: &mut Session) -> Result<(), String> {
    verify_account(app, session, true).await.map(|_| ())
}

async fn verify_account(app: &AppHandle, session: &mut Session, from_page: bool) -> Result<ConnectionStatus, String> {
    let result = async {
        transport::ensure_open(app).await?;
        transport::read(app, "account", json!({"fromPage":from_page})).await
    }.await;
    let value = match result {
        Ok(value) => value,
        Err(error) => { session.reset(); transport::stop_audio(app); transport::stop_article_audio(app,None); return Err(error); }
    };
    let owner = match vocabulary::id(&value["id"]) {
        Ok(owner) => owner,
        Err(_) => { session.reset(); transport::stop_audio(app); transport::stop_article_audio(app,None); transport::open(app)?; return Err("请先在爱听写窗口完成登录".into()); }
    };
    if value["sessionChanged"] == true && session.owner.is_some() {
        session.reset();
        transport::stop_audio(app);
        transport::stop_article_audio(app, None);
        return Err("爱听写登录状态已变化，请重新连接后加载题库".into());
    }
    if let Err(error)=session.accept_owner(owner) {transport::stop_audio(app);transport::stop_article_audio(app,None);return Err(error);}
    Ok(ConnectionStatus {
        connected: true,
        member_status: value["memberStatus"].as_str().unwrap_or("").to_owned(),
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogBook {
    id: String,
    title: String,
    word_count: u64,
    chapter_count: u64,
    available: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogChapter {
    id: String,
    title: String,
}

#[tauri::command]
pub async fn idictation_open_login(app: AppHandle, account: State<'_, Account>) -> Result<(), String> {
    let _session = account.0.lock().await;
    transport::open(&app)
}

#[tauri::command]
pub async fn idictation_connect(app: AppHandle, account: State<'_, Account>) -> Result<ConnectionStatus, String> {
    let mut session = account.0.lock().await;
    let status = verify_account(&app, &mut session, true).await.map_err(|e| format!("连接账号失败 · {e}"))?;
    session.directory = Default::default();
    transport::hide(&app)?;
    Ok(status)
}

#[tauri::command]
pub async fn idictation_disconnect(app: AppHandle, account: State<'_, Account>) -> Result<(), String> {
    let mut session = account.0.lock().await;
    session.reset();
    transport::disconnect(&app)
}

fn catalog(session: &mut Session, data: Value) -> Result<Vec<CatalogBook>, String> {
    let rows = data.as_array().filter(|rows| rows.len() <= 5000).ok_or("词书目录格式异常")?;
    let mut books = HashMap::new();
    let mut output = Vec::new();
    for row in rows {
        if row["type"] != "lexicon" { continue; }
        let book: SourceBook = serde_json::from_value(row.clone()).map_err(|_| "词书信息不完整")?;
        let id = vocabulary::id(&book.id)?;
        let available = !vocabulary::enabled(&book.need_buy) || vocabulary::enabled(&book.already_buy);
        output.push(CatalogBook { id: id.clone(), title: book.name.clone(),
            word_count: row["word_total"].as_u64().unwrap_or(0),
            chapter_count: row["chapter_total"].as_u64().unwrap_or(0), available });
        if books.insert(id, book).is_some() { return Err("词书目录存在重复身份".into()); }
    }
    session.books = books;
    session.chapters.clear();
    Ok(output)
}

fn accessible_book(session: &Session, book_id: &str) -> Result<SourceBook, String> {
    let book = session.books.get(book_id).ok_or("请先从当前账号目录选择词书")?;
    if vocabulary::enabled(&book.need_buy) && !vocabulary::enabled(&book.already_buy) {
        return Err("该词书需要原站购书权限".into());
    }
    Ok(book.clone())
}

#[tauri::command]
pub async fn idictation_books(app: AppHandle, account: State<'_, Account>, scope: String) -> Result<Vec<CatalogBook>, String> {
    let scene = match scope.as_str() { "mine" => 2, "ielts" => 158, _ => return Err("不支持的词书分类".into()) };
    let mut session = account.0.lock().await;
    session.books.clear();
    session.chapters.clear();
    let scope = json!({"s_id":scene,"check_data":1,"scene_type":1});
    super::directory::load(&app, &mut session, "books", scope, |session, value| {
        catalog(session, value.clone()).map_err(|e| format!("校验词书目录失败 · {e}"))
    }).await
}

#[tauri::command]
pub async fn idictation_chapters(app: AppHandle, account: State<'_, Account>, book_id: String) -> Result<Vec<CatalogChapter>, String> {
    let mut session = account.0.lock().await;
    let book = accessible_book(&session, &book_id)?;
    session.chapters.retain(|(book, _), _| book != &book_id);
    super::directory::load(&app, &mut session, "chapters", json!({"g_id":book.id}), |session, value| {
        chapter_catalog(session, &book_id, value)
    }).await
}

fn chapter_catalog(session: &mut Session, book_id: &str, value: &Value) -> Result<Vec<CatalogChapter>, String> {
    let chapters: Chapters = serde_json::from_value(value.clone()).map_err(|_| "章节目录格式异常")?;
    let mut additions = HashMap::new();
    let mut output = Vec::new();
    for (position, chapter) in chapters.chapters.into_iter().flat_map(|g| g.list).enumerate() {
        if position >= 2000 { return Err("词书章节过多".into()); }
        let id = vocabulary::id(&chapter.id)?;
        if vocabulary::id(&chapter.g_id)? != book_id { return Err("章节不属于当前词书".into()); }
        output.push(CatalogChapter { id: id.clone(), title: chapter.name.clone() });
        if additions.insert((book_id.to_owned(), id), (chapter, position as u32)).is_some() {
            return Err("章节目录存在重复身份".into());
        }
    }
    session.chapters.extend(additions);
    Ok(output)
}

#[tauri::command]
pub async fn idictation_sync_chapter(app: AppHandle, account: State<'_, Account>, db: State<'_, AppDb>,
    book_id: String, chapter_id: String) -> Result<books::ImportResult, String>
{
    let mut session = account.0.lock().await;
    verify(&app, &mut session).await?;
    let book = accessible_book(&session, &book_id)?;
    let (chapter, position) = session.chapters.get(&(book_id, chapter_id))
        .cloned().ok_or("请先从当前词书目录选择章节")?;
    // Matches the product's special-book table in index-f5cb0b84.js (fa/or).
    let compact = if [947261, 947262, 947263, 947264, 947265].contains(&book.id.as_u64().unwrap_or(0)) { 0 } else { 1 };
    let value = transport::read(&app, "words", json!({"c_id":chapter.id,"compact":compact,"pagesize":9999})).await?;
    verify(&app, &mut session).await?;
    let page: WordPage = serde_json::from_value(value).map_err(|_| "词条返回不完整")?;
    let input = vocabulary::convert_unit(session.owner.as_deref().ok_or("尚未连接账号")?, &book, &chapter, position, page)?;
    db.with_conn(|conn| books::import_unit(conn, &input)).map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "../../developer/tests/rust/idictation_service.rs"]
mod tests;
