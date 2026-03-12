-- Generic API response cache for offline support across all sections
CREATE TABLE IF NOT EXISTS cached_api_responses (
    cache_key TEXT PRIMARY KEY,
    response_json TEXT NOT NULL,
    cached_at TEXT NOT NULL DEFAULT (datetime('now'))
);
