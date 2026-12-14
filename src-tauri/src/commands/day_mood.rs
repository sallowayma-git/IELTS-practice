use chrono::Utc;
use ielts_db::day_mood::{self, DayMoods};
use ielts_db::DbResult;
use ielts_domain::{CommandResponse, ErrorEnvelope};
use tauri::Manager;

use crate::app::state::AppDb;

/// The monster of each day in a range, and of today.
#[tauri::command]
pub async fn day_moods(app: tauri::AppHandle, from: String, to: String) -> CommandResponse<DayMoods> {
    answer(app.state::<AppDb>().with_conn(|conn| day_mood::day_moods(conn, &from, &to, &Utc::now())))
}

/// The learner's own pick for a day; `null` hands the day back to the rule.
#[tauri::command]
pub async fn day_mood_set(app: tauri::AppHandle, day: String, mood: Option<String>) -> CommandResponse<DayMoods> {
    answer(app.state::<AppDb>().with_conn(|conn| day_mood::set_day_mood(conn, &day, mood.as_deref(), &Utc::now())))
}

fn answer(result: DbResult<DayMoods>) -> CommandResponse<DayMoods> {
    match result {
        Ok(moods) => CommandResponse::success(moods),
        Err(error) => CommandResponse::failure(ErrorEnvelope::new("day_mood.rejected", error.to_string(), false)),
    }
}
