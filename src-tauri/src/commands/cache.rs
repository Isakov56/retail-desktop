use crate::db::DbState;
use tauri::State;

/// Maximum size for a single cached response (10 MB).
/// Prevents unbounded SQLite growth from very large payloads.
const MAX_CACHE_RESPONSE_BYTES: usize = 10 * 1024 * 1024;

/// Store an API response in the generic cache
#[tauri::command]
pub fn cache_api_response(
    db: State<'_, DbState>,
    cache_key: String,
    response_json: String,
) -> Result<(), String> {
    if response_json.len() > MAX_CACHE_RESPONSE_BYTES {
        return Err(format!(
            "Response too large to cache ({} bytes, max {})",
            response_json.len(),
            MAX_CACHE_RESPONSE_BYTES
        ));
    }
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT OR REPLACE INTO cached_api_responses (cache_key, response_json, cached_at) VALUES (?1, ?2, datetime('now'))",
        rusqlite::params![cache_key, response_json],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Retrieve a cached API response by key
#[tauri::command]
pub fn get_cached_api_response(
    db: State<'_, DbState>,
    cache_key: String,
) -> Result<Option<String>, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let result = conn
        .query_row(
            "SELECT response_json FROM cached_api_responses WHERE cache_key = ?1",
            [&cache_key],
            |row| row.get::<_, String>(0),
        )
        .ok();
    Ok(result)
}

/// Store a sync metadata value
#[tauri::command]
pub fn set_sync_meta(
    db: State<'_, DbState>,
    key: String,
    value: String,
) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT OR REPLACE INTO sync_metadata (key, value, updated_at) VALUES (?1, ?2, datetime('now'))",
        rusqlite::params![key, value],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Retrieve a sync metadata value
#[tauri::command]
pub fn get_sync_meta(
    db: State<'_, DbState>,
    key: String,
) -> Result<Option<String>, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    let result = conn
        .query_row(
            "SELECT value FROM sync_metadata WHERE key = ?1",
            [&key],
            |row| row.get::<_, String>(0),
        )
        .ok();
    Ok(result)
}

/// Evict stale cache entries and clean up old synced transactions.
/// - Generic cache entries older than 7 days are removed
/// - Synced transactions older than 30 days are removed
#[tauri::command]
pub fn evict_stale_cache(db: State<'_, DbState>) -> Result<serde_json::Value, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;

    let cache_deleted: usize = conn
        .execute(
            "DELETE FROM cached_api_responses WHERE cached_at < datetime('now', '-7 days')",
            [],
        )
        .map_err(|e| e.to_string())?;

    let tx_deleted: usize = conn
        .execute(
            "DELETE FROM pending_transactions WHERE sync_status = 'synced' AND synced_at < datetime('now', '-30 days')",
            [],
        )
        .map_err(|e| e.to_string())?;

    Ok(serde_json::json!({
        "cacheEntriesRemoved": cache_deleted,
        "syncedTransactionsRemoved": tx_deleted,
    }))
}
