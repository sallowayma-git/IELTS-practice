# IELTS desktop updater patch

This copies the Rust build inputs and licenses from the crates.io release of
`tauri-plugin-updater` 2.10.1, from Tauri plugins-workspace commit
`d6a3898001a4bcc659e045f9501498751b77dbe6`.

The local change is confined to `src/updater.rs`. It adds a bounded raw-response
verifier before JSON parsing and target resolution. The desktop app checks the
signed channel's SHA-256 digest here. Tauri parses the same response buffer and
keeps its normal package selection, verification, and installation logic.

When upgrading this dependency, compare against the new upstream package and
remove the patch if upstream offers the same authenticated-response hook.
