-- Favorites are private to the remote account that authorized the original write.
ALTER TABLE user_booru_sites ADD COLUMN favorite_account_revision TEXT NOT NULL DEFAULT '';
UPDATE user_booru_sites SET favorite_account_revision = lower(hex(randomblob(16)));

CREATE TRIGGER favorite_account_revision_insert
AFTER INSERT ON user_booru_sites WHEN NEW.favorite_account_revision = ''
BEGIN
  UPDATE user_booru_sites SET favorite_account_revision = lower(hex(randomblob(16))) WHERE id = NEW.id;
END;

CREATE TRIGGER favorite_account_revision_update
AFTER UPDATE OF base_url, engine, username, session_cookie ON user_booru_sites
WHEN OLD.base_url IS NOT NEW.base_url OR OLD.engine IS NOT NEW.engine
  OR OLD.username IS NOT NEW.username
  OR (NEW.engine IN ('furaffinity', 'gelbooru') AND OLD.session_cookie IS NOT NEW.session_cookie)
BEGIN
  UPDATE user_booru_sites SET favorite_account_revision = lower(hex(randomblob(16))) WHERE id = NEW.id;
END;

-- A row that predates account binding is kept for reconciliation through Sync Favorites.
ALTER TABLE pending_favorites ADD COLUMN account_revision TEXT;
ALTER TABLE pending_favorites ADD COLUMN intent_id TEXT;
