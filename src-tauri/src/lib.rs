mod commands;
mod domain;
mod infrastructure;

use infrastructure::search::SearchCancellation;
use infrastructure::settings::SettingsStore;
use infrastructure::{lifecycle::LifecycleState, menu};
use tauri::{Emitter, Manager};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            infrastructure::lifecycle::queue_supported_arguments(app, args);
            infrastructure::lifecycle::reveal_main_window(app);
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_persisted_scope::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(SettingsStore::default())
        .manage(infrastructure::knowledge::KnowledgeStore::default())
        .manage(SearchCancellation::default())
        .manage(LifecycleState::default())
        .manage(commands::raster_export::RasterExportStore::default())
        .manage(infrastructure::workspace::DocumentWriteCoordinator::default())
        .register_uri_scheme_protocol("xmd", infrastructure::protocol::handle_xmd)
        .setup(|app| {
            let handle = app.handle().clone();
            let knowledge_handle = handle.clone();
            std::thread::spawn(move || loop {
                let store = knowledge_handle.state::<infrastructure::knowledge::KnowledgeStore>();
                let _ = store.with_spaces(&knowledge_handle, |_, _| Ok(()));
                std::thread::sleep(std::time::Duration::from_secs(1));
            });
            let settings = app.state::<SettingsStore>().get(&handle)?;
            menu::install(&handle, &settings.language, &settings.shortcuts)?;
            infrastructure::lifecycle::queue_supported_arguments(&handle, std::env::args().skip(1));
            Ok(())
        })
        .on_menu_event(|app, event| menu::handle_event(app, event.id().as_ref()))
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                let lifecycle = window.state::<LifecycleState>();
                if !lifecycle.is_quit_confirmed() {
                    api.prevent_close();
                    let _ = window.emit("menu-action", "query-dirty");
                }
            }
            // Dropping a file onto the window opens it, exactly like the
            // "Open With" file-association and CLI-argument paths: route every
            // dropped path through the same capability filter + scope grant +
            // `open-path` emit.
            //
            // This arm is the *only* observer of an OS file drop. Tauri's
            // drag-drop handler (`dragDropEnabled` defaults to true) always
            // reports the drop as handled, so wry never forwards it to the
            // WebView: the page sees no `drop` event and cannot navigate to the
            // raw `file://` URL. Anything not handled here is therefore lost —
            // hence the report back to the frontend, which turns an empty drop
            // into a message instead of silence.
            tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) => {
                let handle = window.app_handle();
                let raw_paths: Vec<String> = paths
                    .iter()
                    .map(|path| path.to_string_lossy().into_owned())
                    .collect();
                let report = infrastructure::lifecycle::open_dropped_paths(
                    handle,
                    raw_paths.iter().map(String::as_str),
                );
                if report.opened > 0 {
                    infrastructure::lifecycle::reveal_main_window(handle);
                }
                let _ = window.emit("drop-report", report);
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::app::get_app_info,
            commands::app::frontend_ready,
            commands::app::quit_confirmed,
            commands::app::trigger_menu_action,
            commands::app::open_with_default,
            commands::assets::read_remote_image,
            commands::assets::allow_background_image,
            commands::assets::authorize_asset_search_directory,
            commands::knowledge::knowledge_info,
            commands::knowledge::knowledge_authorize,
            commands::knowledge::knowledge_revoke,
            commands::knowledge::knowledge_search,
            commands::knowledge::knowledge_rebuild,
            commands::knowledge::knowledge_set_git,
            commands::knowledge::knowledge_set_workspace_git,
            commands::knowledge::knowledge_snapshot,
            commands::knowledge::knowledge_history,
            commands::knowledge::knowledge_version,
            commands::knowledge::knowledge_diff,
            commands::knowledge::knowledge_restore_revision,
            commands::knowledge::knowledge_restore,
            commands::workspace::open_folder_path,
            commands::workspace::open_containing_folder,
            commands::workspace::read_file,
            commands::workspace::stat_path,
            commands::workspace::read_binary_file,
            commands::workspace::write_file,
            commands::workspace::write_binary_file,
            commands::raster_export::begin_raster_export,
            commands::raster_export::append_raster_export,
            commands::raster_export::finish_raster_export,
            commands::raster_export::cancel_raster_export,
            commands::workspace::read_dir,
            commands::workspace::list_files,
            commands::workspace::create_file,
            commands::workspace::create_dir,
            commands::workspace::rename_item,
            commands::workspace::move_item,
            commands::workspace::trash_item,
            commands::drafts::list_drafts,
            commands::drafts::read_draft,
            commands::drafts::save_draft,
            commands::drafts::delete_draft,
            commands::settings::get_settings,
            commands::settings::set_settings,
            commands::themes::install_theme_from_url,
            commands::themes::list_installed_themes,
            commands::themes::remove_installed_theme,
            commands::search_focus_effects::install_search_focus_effect_from_url,
            commands::search_focus_effects::list_installed_search_focus_effects,
            commands::search_focus_effects::remove_installed_search_focus_effect,
            commands::search::search_in_folder,
            commands::search::cancel_search,
            commands::attachment::save_attachment,
            commands::pandoc::pandoc_status,
            commands::pandoc::export_docx,
            commands::pandoc::import_docx,
            commands::pandoc::export_pandoc_default_template,
            commands::pandoc::preview_academic_docx,
        ])
        .build(tauri::generate_context!())
        .expect("failed to build ContextMD");

    app.run(|app, event| match event {
        tauri::RunEvent::ExitRequested { api, code, .. } => {
            let lifecycle = app.state::<LifecycleState>();
            if code.is_none() && !lifecycle.is_quit_confirmed() {
                api.prevent_exit();
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.emit("menu-action", "query-dirty");
                }
            }
        }
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Opened { urls } => {
            for url in urls {
                if let Ok(path) = url.to_file_path() {
                    infrastructure::lifecycle::queue_supported_path(app, &path.to_string_lossy());
                }
            }
            infrastructure::lifecycle::reveal_main_window(app);
        }
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen { .. } => {
            infrastructure::lifecycle::reveal_main_window(app);
        }
        _ => {}
    });
}
