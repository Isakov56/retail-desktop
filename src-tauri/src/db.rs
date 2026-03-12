use rusqlite::Connection;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::AppHandle;
use tauri::Manager;

pub struct DbState(pub Mutex<Connection>);

/// Get the database file path in the app's data directory
fn db_path(app: &AppHandle) -> PathBuf {
    let app_dir = app
        .path()
        .app_data_dir()
        .expect("Failed to get app data dir");
    fs::create_dir_all(&app_dir).expect("Failed to create app data dir");
    app_dir.join("invento_pos.db")
}

/// Initialize the database connection and run migrations
pub fn init_db(app: &AppHandle) -> Connection {
    let path = db_path(app);
    log::info!("Opening database at: {:?}", path);

    let conn = Connection::open(&path).expect("Failed to open database");

    // Enable WAL mode for better concurrent read performance
    conn.execute_batch("PRAGMA journal_mode=WAL;")
        .expect("Failed to set WAL mode");

    // Retry for up to 5 seconds on SQLITE_BUSY instead of failing immediately
    conn.execute_batch("PRAGMA busy_timeout=5000;")
        .expect("Failed to set busy_timeout");

    // NORMAL sync is safe with WAL and much faster than FULL
    conn.execute_batch("PRAGMA synchronous=NORMAL;")
        .expect("Failed to set synchronous mode");

    run_migrations(&conn);

    conn
}

fn run_migrations(conn: &Connection) {
    let migration_sql = include_str!("../migrations/001_init.sql");
    conn.execute_batch(migration_sql)
        .expect("Failed to run migrations");

    let migration_002 = include_str!("../migrations/002_api_cache.sql");
    conn.execute_batch(migration_002)
        .expect("Failed to run migration 002");

    let migration_003 = include_str!("../migrations/003_sync_metadata.sql");
    conn.execute_batch(migration_003)
        .expect("Failed to run migration 003");

    let migration_004 = include_str!("../migrations/004_offline_auth.sql");
    conn.execute_batch(migration_004)
        .expect("Failed to run migration 004");

    log::info!("Database migrations completed");
}
