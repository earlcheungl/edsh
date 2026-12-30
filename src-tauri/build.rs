fn main() {
    // Declare the shell-owned IPC commands so Tauri generates their ACL
    // permissions; the remote harness page can invoke only these commands.
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new().commands(&[
                "lite_get_settings",
                "lite_save_settings",
                "lite_restart_harness",
                "lite_recover_profile",
                "lite_quit",
                "lite_notify",
                "lite_reveal_last_download",
                "lite_set_web_notifications",
                "lite_set_language",
                "lite_set_theme",
                "lite_read_clipboard_images",
                "lite_get_lan_share",
                "lite_set_lan_share",
                "lite_get_update_state",
                "lite_check_update",
                "lite_download_update",
                "lite_install_update",
            ]),
        ),
    )
    .expect("failed to run tauri-build");
}
