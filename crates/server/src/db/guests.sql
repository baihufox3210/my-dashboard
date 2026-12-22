-- Visitors who signed in with GitHub, so their messages carry their name. Without it a message is anonymous.
ALTER TABLE guestbook ADD COLUMN github TEXT NOT NULL DEFAULT '';

CREATE TABLE guest_sessions (
  token TEXT PRIMARY KEY,
  github_id INTEGER NOT NULL,
  login TEXT NOT NULL,
  name TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  expires_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
