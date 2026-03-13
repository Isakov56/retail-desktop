mod commands;
mod db;

use db::{init_db, DbState};
use std::sync::Mutex;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let conn = init_db(&app.handle());
            app.manage(DbState(Mutex::new(conn)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // Products
            commands::products::cache_products,
            commands::products::get_cached_products,
            // Promotions
            commands::promotions::cache_promotions,
            commands::promotions::get_cached_promotions,
            // Transactions
            commands::transactions::queue_transaction,
            commands::transactions::get_pending_count,
            commands::transactions::get_pending_transactions,
            // Sync
            commands::sync::sync_pending_transactions,
            commands::sync::refresh_products_cache,
            // Network
            commands::network::check_online,
            // Generic API cache + sync metadata
            commands::cache::cache_api_response,
            commands::cache::get_cached_api_response,
            commands::cache::set_sync_meta,
            commands::cache::get_sync_meta,
            commands::cache::evict_stale_cache,
            // Offline auth
            commands::auth::cache_login,
            commands::auth::offline_login,
            commands::auth::clear_cached_login,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Invento POS");
}
