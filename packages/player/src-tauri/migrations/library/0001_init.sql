CREATE TABLE library_roots (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    path TEXT NOT NULL UNIQUE,
    added_at INTEGER NOT NULL,
    last_scan_at INTEGER
);

CREATE TABLE tracks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    root_id INTEGER NOT NULL REFERENCES library_roots(id) ON DELETE CASCADE,
    path TEXT NOT NULL UNIQUE,
    file_name TEXT NOT NULL,
    title TEXT NOT NULL,
    artist TEXT,
    album TEXT,
    duration_ms INTEGER,
    track_no INTEGER,
    format TEXT NOT NULL,
    file_size INTEGER NOT NULL,
    modified_ms INTEGER NOT NULL,
    artwork_hash TEXT,
    artwork_ext TEXT,
    available INTEGER NOT NULL DEFAULT 1 CHECK (available IN (0, 1)),
    unavailable_since INTEGER,
    indexed_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE INDEX idx_tracks_root ON tracks(root_id);
CREATE INDEX idx_tracks_title ON tracks(title COLLATE NOCASE, id);
CREATE INDEX idx_tracks_artist ON tracks(artist COLLATE NOCASE, id);
CREATE INDEX idx_tracks_album ON tracks(album COLLATE NOCASE, id);
CREATE INDEX idx_tracks_available ON tracks(available, id);
CREATE INDEX idx_tracks_artwork ON tracks(artwork_hash) WHERE artwork_hash IS NOT NULL;

CREATE TABLE import_jobs (
    id TEXT PRIMARY KEY,
    root_id INTEGER NOT NULL REFERENCES library_roots(id) ON DELETE CASCADE,
    root_path TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending', 'running', 'completed', 'cancelled', 'interrupted', 'failed')),
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    total INTEGER NOT NULL DEFAULT 0,
    processed INTEGER NOT NULL DEFAULT 0,
    imported INTEGER NOT NULL DEFAULT 0,
    updated INTEGER NOT NULL DEFAULT 0,
    unchanged INTEGER NOT NULL DEFAULT 0,
    skipped INTEGER NOT NULL DEFAULT 0,
    failed INTEGER NOT NULL DEFAULT 0,
    current_path TEXT,
    error TEXT
);

CREATE INDEX idx_import_jobs_created ON import_jobs(created_at DESC);

CREATE TABLE import_job_items (
    job_id TEXT NOT NULL REFERENCES import_jobs(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('pending', 'done', 'failed')),
    error TEXT,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (job_id, path)
);

CREATE INDEX idx_import_job_items_status ON import_job_items(job_id, status);

CREATE TABLE library_meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

INSERT INTO library_meta (key, value) VALUES ('catalog_version', '0');
