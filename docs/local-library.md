# local library v1

status: native spine implemented. no browser UI yet. no tag writing, playback wiring, folder watcher, analysis or DJ import.

the library lives in its own sqlite database (`databases/library.db`), opened through `db::open_recovering` with the shared WAL, busy timeout, bounded cache and corrupt-file quarantine rules. migrations are forward-only under `packages/player/src-tauri/migrations/library/`. a damaged database is moved aside as `library.db.corrupt-<unix>` with its sidecars and a fresh one starts; a newer schema migration error is left in place and reported as an error. the frontend can read the one-time recovery notice with `library_take_recovery_notice`.

## what is stored

- `library_roots`: canonical folder paths that were imported.
- `tracks`: canonical file path identity, basic tags (title, artist, album, duration, track number), format, size, mtime, content-addressed artwork hash, availability and `unavailable_since`, timestamps.
- `import_jobs` and `import_job_items`: folder import report/progress and the pending/done/failed path list so cancelled or interrupted imports resume unfinished files. finished files are skipped on re-import when size and mtime are unchanged.
- `library_meta`: `catalog_version`, bumped on catalog writes.

track identity is the canonical path, so importing the same folder through a symlink reuses the same root and rows. directory symlinks inside an imported folder are not followed (loops and outside trees are skipped). audio extensions: mp3, flac, wav, ogg, oga, opus, m4a, aac, aiff, aif, wma, ape, wv, mpc, mp4.

## commands

| command | purpose |
| --- | --- |
| `library_import_start(path)` | scan a folder, create a persisted job and run it in the background; returns the job snapshot |
| `library_import_resume(job_id)` | continue pending items of an interrupted/cancelled job in the background |
| `library_import_cancel(job_id)` | cooperative cancel; pending items stay persisted for resume |
| `library_import_status(job_id)` | current job progress/counters/current path/error |
| `library_import_jobs()` | recent jobs (last 50) |
| `library_page(request)` | paged tracks at the native boundary; closed sort column and direction, search, root/availability/artist/album filters; page size capped at 200 |
| `library_stats()` | total/available/missing counts, root count and catalog version |
| `library_roots()` / `library_remove_root(root_id)` | list roots / drop root and its catalog rows; audio files are never touched |
| `library_relink(track_id, path)` | point a track at a moved file inside an indexed root, refresh tags, keep the id and mark it available; audio files are never modified |
| `library_artwork_get(hash)` | base64 payload for cached embedded artwork |
| `library_version()` | current catalog change version |
| `library_take_recovery_notice()` | one-time path of a quarantined corrupt library database |

`library://changed` is emitted once after an import/relink/root removal moves the catalog version, with `{ version }`. views can also poll `library_version()`.

## import and availability rules

- a folder walk discovers audio files, counts other files as `skipped`, then reads tags with `lofty`. concurrent tag reads share a 16-slot semaphore across jobs.
- each file is saved in the same transaction that marks its job item done and bumps the catalog version, so a quit or cancel resumes from the pending items.
- corrupt or unreadable audio files fail that item and are reported in `failed` and the item error; the rest of the import continues. untagged valid files fall back to the file stem as title.
- after a completed job, previously available tracks under that root that are no longer in the job's path list are marked unavailable with `unavailable_since`; cancelling or a fatal job error does not mark anything missing.
- re-importing a root updates changed files (size or mtime), imports new files, and marks unchanged available files without rereading tags.

## artwork cache

embedded pictures are stored under the app data `artwork/` directory as `<sha256>.<ext>` (jpg/png/gif/webp/bmp) after checking image magic. single images over 5 MiB are skipped, total cache is capped at 1 GiB, and pruning removes oldest unreferenced files older than one hour until under the cap. referenced artwork is never evicted. artwork is read lazily per visible item; the paged list never includes image bytes.

## frontend API

`packages/player/src/services/localLibrary/` wraps the bindings (including page-request normalization and page-size cap) and `packages/player/src/hooks/useLocalLibraryPage.ts` loads pages with stale-response and double-fetch guards and refreshes on `library://changed`.

## limitations and follow-ups

- no library browser UI yet (tree/album grid/track table, import dialog, job resume/retry prompts). the native API and paged hook are ready for the m5 browser.
- no folder watcher; changes are picked up by re-importing a root. no automatic move/rename pairing during scan; use `library_relink`.
- search is escaped case-insensitive substring matching over title/artist/album/file name, not FTS5 or a field query language.
- tags are read only; no tag editor, ReplayGain scan, analysis/BPM/key, smart playlists, duplicates or DJ/iTunes import.
- non-UTF-8 paths are stored lossily; canonical UTF-8/Unicode paths (including symlinked roots) are handled.
