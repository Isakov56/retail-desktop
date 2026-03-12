use crate::db::DbState;
use tauri::State;

/// Cache login credentials after a successful online login.
/// Stores a bcrypt hash of the password (never plaintext) plus the user/token data.
#[tauri::command]
pub fn cache_login(
    db: State<'_, DbState>,
    email: String,
    password: String,
    user_json: String,
    token: String,
) -> Result<(), String> {
    // Hash the password with bcrypt (cost 10 — fast enough for local use)
    let hash = bcrypt::hash(&password, 10).map_err(|e| format!("bcrypt error: {}", e))?;

    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT OR REPLACE INTO cached_auth (email, password_hash, user_json, token, cached_at)
         VALUES (?1, ?2, ?3, ?4, datetime('now'))",
        rusqlite::params![email, hash, user_json, token],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Attempt offline login by verifying password against cached bcrypt hash.
/// Returns { user_json, token } on success, error on failure.
#[tauri::command]
pub fn offline_login(
    db: State<'_, DbState>,
    email: String,
    password: String,
) -> Result<serde_json::Value, String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;

    let result = conn.query_row(
        "SELECT password_hash, user_json, token FROM cached_auth WHERE email = ?1",
        [&email],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        },
    );

    match result {
        Ok((hash, user_json, token)) => {
            let valid =
                bcrypt::verify(&password, &hash).map_err(|e| format!("bcrypt error: {}", e))?;
            if valid {
                Ok(serde_json::json!({
                    "userJson": user_json,
                    "token": token,
                }))
            } else {
                Err("Invalid email or password".to_string())
            }
        }
        Err(_) => Err("No cached credentials for this account. You must log in online first.".to_string()),
    }
}

/// Clear cached auth for a specific email (on explicit logout).
#[tauri::command]
pub fn clear_cached_login(
    db: State<'_, DbState>,
    email: String,
) -> Result<(), String> {
    let conn = db.0.lock().map_err(|e| e.to_string())?;
    conn.execute("DELETE FROM cached_auth WHERE email = ?1", [&email])
        .map_err(|e| e.to_string())?;
    Ok(())
}
