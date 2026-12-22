CREATE TABLE meta (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT, WITHOUT ROWID;

-- One JSON document per key: `site`, and `legacy-site` with settings only the old version used.
CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL CHECK (json_valid(value)),
  saved_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

-- Published articles and projects. Unpublished work lives in `drafts`, so no public query can leak it.
CREATE TABLE posts (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('article', 'project')),
  title TEXT NOT NULL CHECK (title <> ''),
  summary TEXT NOT NULL DEFAULT '',
  body TEXT NOT NULL DEFAULT '',
  category TEXT NOT NULL DEFAULT '',
  tags TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(tags)),
  cover TEXT NOT NULL DEFAULT '',
  cover_x REAL NOT NULL DEFAULT 50,
  cover_y REAL NOT NULL DEFAULT 50,
  cover_scale REAL NOT NULL DEFAULT 1,
  link TEXT NOT NULL DEFAULT '',
  document TEXT NOT NULL DEFAULT '',
  document_name TEXT NOT NULL DEFAULT '',
  seo_title TEXT NOT NULL DEFAULT '',
  seo_description TEXT NOT NULL DEFAULT '',
  published_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
CREATE INDEX posts_newest ON posts (kind, published_at DESC);

-- A draft of a published post has the post's id; a new one becomes a post with the same id.
CREATE TABLE drafts (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('article', 'project')),
  data TEXT NOT NULL CHECK (json_valid(data)),
  saved_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE revisions (
  id INTEGER PRIMARY KEY,
  post_id TEXT NOT NULL,
  data TEXT NOT NULL CHECK (json_valid(data)),
  saved_at INTEGER NOT NULL
) STRICT;
CREATE INDEX revisions_of_post ON revisions (post_id, id DESC);

CREATE TABLE friends (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  introduction TEXT NOT NULL DEFAULT '',
  url TEXT NOT NULL,
  avatar TEXT NOT NULL DEFAULT '',
  avatar_x REAL NOT NULL DEFAULT 50,
  avatar_y REAL NOT NULL DEFAULT 50,
  avatar_scale REAL NOT NULL DEFAULT 1,
  position INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE tracks (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  file TEXT NOT NULL,
  file_name TEXT NOT NULL DEFAULT '',
  fingerprint TEXT NOT NULL DEFAULT '',
  seconds INTEGER NOT NULL DEFAULT 0,
  position INTEGER NOT NULL,
  created_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE guestbook (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  message TEXT NOT NULL,
  mood TEXT NOT NULL,
  ip TEXT NOT NULL DEFAULT '',
  reply TEXT NOT NULL DEFAULT '',
  replied_at INTEGER,
  created_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
CREATE INDEX guestbook_newest ON guestbook (created_at DESC, id);

CREATE TABLE reactions (
  post_id TEXT NOT NULL,
  kind TEXT NOT NULL,
  voter TEXT NOT NULL,
  at INTEGER NOT NULL,
  PRIMARY KEY (post_id, kind, voter)
) STRICT, WITHOUT ROWID;

-- Files the site knows about. `legacy` files were there before this version and are never cleaned up.
CREATE TABLE uploads (
  name TEXT PRIMARY KEY,
  mime TEXT NOT NULL,
  original_name TEXT NOT NULL DEFAULT '',
  bytes INTEGER NOT NULL,
  width INTEGER NOT NULL DEFAULT 0,
  height INTEGER NOT NULL DEFAULT 0,
  animated INTEGER NOT NULL DEFAULT 0,
  legacy INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE sessions (
  token TEXT PRIMARY KEY,
  ip TEXT NOT NULL DEFAULT '',
  browser TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL,
  expires_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE activity (
  id INTEGER PRIMARY KEY,
  at INTEGER NOT NULL,
  action TEXT NOT NULL,
  subject TEXT NOT NULL,
  title TEXT NOT NULL DEFAULT ''
) STRICT;

-- Totals outlive single visits. Days are Taiwanese calendar days.
CREATE TABLE daily_views (
  day TEXT NOT NULL,
  page TEXT NOT NULL,
  post_id TEXT NOT NULL DEFAULT '',
  device TEXT NOT NULL DEFAULT '',
  source TEXT NOT NULL DEFAULT '',
  views INTEGER NOT NULL,
  PRIMARY KEY (day, page, post_id, device, source)
) STRICT, WITHOUT ROWID;

CREATE TABLE daily_regions (
  day TEXT NOT NULL,
  country TEXT NOT NULL,
  region TEXT NOT NULL,
  views INTEGER NOT NULL,
  PRIMARY KEY (day, country, region)
) STRICT, WITHOUT ROWID;

CREATE TABLE visits (
  id INTEGER PRIMARY KEY,
  at INTEGER NOT NULL,
  day TEXT NOT NULL,
  ip TEXT NOT NULL,
  session TEXT NOT NULL DEFAULT '',
  page TEXT NOT NULL,
  path TEXT NOT NULL DEFAULT '',
  post_id TEXT NOT NULL DEFAULT '',
  source TEXT NOT NULL DEFAULT '',
  referrer TEXT NOT NULL DEFAULT '',
  device TEXT NOT NULL DEFAULT '',
  browser TEXT NOT NULL DEFAULT '',
  os TEXT NOT NULL DEFAULT '',
  country TEXT NOT NULL DEFAULT '',
  region TEXT NOT NULL DEFAULT '',
  city TEXT NOT NULL DEFAULT '',
  user_agent TEXT NOT NULL DEFAULT ''
) STRICT;
CREATE INDEX visits_by_day ON visits (day);
CREATE INDEX visits_by_ip ON visits (ip, id);
