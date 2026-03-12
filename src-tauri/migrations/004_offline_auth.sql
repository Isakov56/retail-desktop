-- Cached auth credentials for offline login on the desktop app.
-- Stores a bcrypt hash (never the plaintext password) + user/token data
-- so the POS can be unlocked without hitting the server.
CREATE TABLE IF NOT EXISTS cached_auth (
    email TEXT PRIMARY KEY,
    password_hash TEXT NOT NULL,
    user_json TEXT NOT NULL,
    token TEXT NOT NULL,
    cached_at TEXT NOT NULL DEFAULT (datetime('now'))
);
