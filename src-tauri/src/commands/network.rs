/// Check if the remote API is reachable.
/// Uses the public /health endpoint — no auth needed, always returns 200 when server is up.
#[tauri::command]
#[allow(unused_variables)]
pub async fn check_online(api_base_url: String, auth_token: String) -> Result<bool, String> {
    // Derive health URL: strip trailing /api and append /health
    let base = api_base_url.trim_end_matches('/');
    let health_url = if let Some(prefix) = base.strip_suffix("/api") {
        format!("{}/health", prefix)
    } else {
        // Fallback: just append /health to whatever we have
        format!("{}/health", base)
    };

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .map_err(|e| e.to_string())?;

    match client
        .get(&health_url)
        .send()
        .await
    {
        // Any HTTP response means the server is reachable (even 404/500)
        Ok(_) => Ok(true),
        // Connection/timeout error means offline
        Err(_) => Ok(false),
    }
}
