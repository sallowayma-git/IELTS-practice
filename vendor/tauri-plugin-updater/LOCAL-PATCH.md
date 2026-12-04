# IELTS desktop updater patch

This copies the Rust build inputs and licenses from the crates.io release of
`tauri-plugin-updater` 2.10.1, from Tauri plugins-workspace commit
`d6a3898001a4bcc659e045f9501498751b77dbe6`.

The local response verifier bounds the raw response before JSON parsing and
target resolution. The desktop app checks the signed channel's SHA-256 digest,
and Tauri parses the same response buffer.

On Windows, the updater checks the `ShellExecuteW` result before retaining the
extracted files, calling the cleanup hook, and exiting. A failed launch returns
the shell status to the caller, drops the extracted files, and allows the app
to retry using its verified staged package.

When upgrading this dependency, compare both changes against the new upstream
package. Run `cargo test -p tauri-plugin-updater --lib --locked` on Windows to
verify the launch, cleanup, and exit decisions.
