-- A better copy that turned out to be the very same file was recorded as replacing itself. No
-- device can apply that record; the next full sync withdraws it from the sync folder.
DELETE FROM file_replacements WHERE old_sha256 = new_sha256;
