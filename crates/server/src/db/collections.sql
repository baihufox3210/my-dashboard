-- Collections: several articles under one cover. SQLite cannot change a CHECK, so both tables are made anew.
CREATE TABLE new_posts (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('article', 'project', 'collection')),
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
  updated_at INTEGER NOT NULL,
  -- Ids of the articles in a collection, in their order.
  members TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(members))
) STRICT, WITHOUT ROWID;
INSERT INTO new_posts (id, kind, title, summary, body, category, tags, cover, cover_x, cover_y, cover_scale, link, document,
    document_name, seo_title, seo_description, published_at, updated_at)
  SELECT id, kind, title, summary, body, category, tags, cover, cover_x, cover_y, cover_scale, link, document,
    document_name, seo_title, seo_description, published_at, updated_at FROM posts;
DROP TABLE posts;
ALTER TABLE new_posts RENAME TO posts;
CREATE INDEX posts_newest ON posts (kind, published_at DESC);

CREATE TABLE new_drafts (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('article', 'project', 'collection')),
  data TEXT NOT NULL CHECK (json_valid(data)),
  saved_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
INSERT INTO new_drafts (id, kind, data, saved_at) SELECT id, kind, data, saved_at FROM drafts;
DROP TABLE drafts;
ALTER TABLE new_drafts RENAME TO drafts;
