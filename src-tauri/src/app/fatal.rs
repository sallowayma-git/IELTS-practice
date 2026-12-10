//! Startup failures the user must see. Release builds are `windows_subsystem =
//! "windows"`, so stderr goes nowhere: the error is logged to a file and shown
//! in a native message box.

use std::io::Write;
use std::path::Path;

/// Last-resort diagnostic when the recovery window itself cannot start.
pub fn report_startup_failure(logs_dir: &Path, error: &str) {
    let body = format!("IELTS Atlas 无法打开恢复窗口。\n\n错误：{error}");
    tracing::error!(%error, "recovery window did not start");
    append_log(logs_dir, &body);
    show_error_dialog("IELTS Atlas 无法启动", &body);
}

fn append_log(logs_dir: &Path, body: &str) {
    // Best effort: the dialog is the primary channel and must still appear.
    if std::fs::create_dir_all(logs_dir).is_err() {
        return;
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(logs_dir.join("startup-error.log"))
    {
        let _ = writeln!(file, "[{}]\n{body}\n", chrono::Utc::now().to_rfc3339());
    }
}

#[cfg(windows)]
fn show_error_dialog(title: &str, body: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }
    let body = wide(body);
    let title = wide(title);
    // SAFETY: both buffers are NUL-terminated UTF-16 and outlive the call; a null
    // owner window makes the box modal to the process.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            body.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(not(windows))]
fn show_error_dialog(title: &str, body: &str) {
    eprintln!("{title}\n\n{body}");
}
