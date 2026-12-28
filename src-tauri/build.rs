fn main() {
    // Declare the shell-owned IPC commands so Tauri generates their ACL
    // permissions; the remote harness page can invoke only these commands.
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new().commands(&[
                "lite_get_settings",
                "lite_save_settings",
                "lite_restart_harness",
                "lite_quit",
                "lite_notify",
                "lite_reveal_last_download",
                "lite_set_web_notifications",
                "lite_set_language",
            ]),
        ),
    )
    .expect("failed to run tauri-build");
}
