use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use lofty::config::WriteOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::tag::{Accessor, Tag, TagType};
use tempfile::TempDir;

use super::artwork::{sha256_hex, ArtworkCache};
use super::types::{ImportJobStatus, LibraryPageRequest, LibrarySortColumn, LibrarySortDirection};
use super::{open_library, Library};

const PNG_BYTES: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, b'I', b'H', b'D', b'R',
];

struct Fixture {
    _dir: TempDir,
    library: Library,
    root: PathBuf,
    artwork_dir: PathBuf,
    db_path: PathBuf,
}

async fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("databases").join("library.db");
    let artwork_dir = dir.path().join("artwork");
    let root = dir.path().join("music");
    fs::create_dir_all(&root).unwrap();
    let (library, moved) = open_library(&db_path, &artwork_dir).await.unwrap();
    assert!(moved.is_none());
    Fixture {
        _dir: dir,
        library,
        root,
        artwork_dir,
        db_path,
    }
}

fn write_wav(path: &Path, seconds: f32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let sample_rate: u32 = 8_000;
    let samples = (sample_rate as f32 * seconds) as u32;
    let data_len = samples * 2;
    let mut bytes = Vec::with_capacity(44 + data_len as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    bytes.resize(44 + data_len as usize, 0);
    fs::write(path, bytes).unwrap();
}

struct Tags<'a> {
    title: Option<&'a str>,
    artist: Option<&'a str>,
    album: Option<&'a str>,
    track_no: Option<u32>,
    artwork: Option<&'a [u8]>,
}

impl Default for Tags<'_> {
    fn default() -> Self {
        Self {
            title: None,
            artist: None,
            album: None,
            track_no: None,
            artwork: None,
        }
    }
}

fn write_track(path: &Path, tags: Tags<'_>) {
    write_wav(path, 0.25);
    let mut tagged = lofty::read_from_path(path).unwrap();
    let mut tag = Tag::new(TagType::Id3v2);
    if let Some(title) = tags.title {
        tag.set_title(title.to_string());
    }
    if let Some(artist) = tags.artist {
        tag.set_artist(artist.to_string());
    }
    if let Some(album) = tags.album {
        tag.set_album(album.to_string());
    }
    if let Some(track_no) = tags.track_no {
        tag.set_track(track_no);
    }
    if let Some(artwork) = tags.artwork {
        tag.push_picture(Picture::new_unchecked(
            PictureType::CoverFront,
            Some(MimeType::Png),
            None,
            artwork.to_vec(),
        ));
    }
    tagged.insert_tag(tag);
    tagged.save_to_path(path, WriteOptions::default()).unwrap();
}

fn write_corrupt(path: &Path) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, b"this is definitely not an audio file").unwrap();
}

fn request(limit: i64, offset: i64) -> LibraryPageRequest {
    LibraryPageRequest {
        limit,
        offset,
        ..Default::default()
    }
}

#[tokio::test]
async fn import_reads_tags_unicode_and_pages_artwork() {
    let fixture = fixture().await;
    let root = &fixture.root;
    write_track(
        &root.join("01 beta.wav"),
        Tags {
            title: Some("Beta"),
            artist: Some("Artist B"),
            album: Some("Album One"),
            track_no: Some(2),
            artwork: Some(PNG_BYTES),
        },
    );
    write_track(
        &root.join("nested/alpha.wav"),
        Tags {
            title: Some("alpha"),
            artist: Some("Artist A"),
            album: Some("Album One"),
            track_no: Some(1),
            artwork: None,
        },
    );
    write_track(
        &root.join("música/日本語 - ñ.wav"),
        Tags {
            title: Some("Canción ñ"),
            artist: Some("Artista Ñ"),
            album: Some("Álbum"),
            track_no: Some(3),
            artwork: None,
        },
    );
    write_track(&root.join("plain song.wav"), Tags::default());
    fs::write(root.join("cover.txt"), b"not audio").unwrap();

    let job = fixture
        .library
        .import_folder(&root.to_string_lossy())
        .await
        .unwrap();
    assert_eq!(job.status, ImportJobStatus::Completed);
    assert_eq!(job.total, 4);
    assert_eq!(job.processed, 4);
    assert_eq!(job.imported, 4);
    assert_eq!(job.updated, 0);
    assert_eq!(job.unchanged, 0);
    assert_eq!(job.failed, 0);
    assert_eq!(job.skipped, 1);

    let page = fixture.library.page(request(10, 0)).await.unwrap();
    assert_eq!(page.total, 4);
    assert!(page.version > 0);
    let titles: Vec<&str> = page
        .items
        .iter()
        .map(|track| track.title.as_str())
        .collect();
    assert_eq!(titles, ["alpha", "Beta", "Canción ñ", "plain song"]);

    let beta = page
        .items
        .iter()
        .find(|track| track.title == "Beta")
        .unwrap();
    assert_eq!(beta.artist.as_deref(), Some("Artist B"));
    assert_eq!(beta.album.as_deref(), Some("Album One"));
    assert_eq!(beta.track_no, Some(2));
    assert!(beta.duration_ms.unwrap_or(0) > 0);
    assert!(beta.available);
    let hash = beta
        .artwork_hash
        .clone()
        .expect("embedded artwork extracted");
    assert_eq!(hash, sha256_hex(PNG_BYTES));
    let payload = fixture
        .library
        .artwork_payload(&hash)
        .await
        .unwrap()
        .expect("cached artwork is readable");
    assert_eq!(payload.mime_type, "image/png");
    assert_eq!(payload.hash, hash);
    assert!(!payload.data.is_empty());
    assert!(fixture.artwork_dir.join(format!("{hash}.png")).is_file());

    let unicode = page
        .items
        .iter()
        .find(|track| track.title == "Canción ñ")
        .unwrap();
    assert!(unicode.path.contains("música"));
    assert_eq!(unicode.artist.as_deref(), Some("Artista Ñ"));

    let plain = page
        .items
        .iter()
        .find(|track| track.title == "plain song")
        .unwrap();
    assert_eq!(plain.artist, None);
    assert_eq!(plain.album, None);
    assert_eq!(plain.track_no, None);

    let version_before = fixture.library.version().await.unwrap();
    let reimport = fixture
        .library
        .import_folder(&root.to_string_lossy())
        .await
        .unwrap();
    assert_eq!(reimport.status, ImportJobStatus::Completed);
    assert_eq!(reimport.imported, 0);
    assert_eq!(reimport.updated, 0);
    assert_eq!(reimport.unchanged, 4);
    assert_eq!(fixture.library.version().await.unwrap(), version_before);
}

#[cfg(unix)]
#[tokio::test]
async fn symlinked_roots_match_and_directory_symlink_loops_are_skipped() {
    use std::os::unix::fs::symlink;

    let fixture = fixture().await;
    let root = &fixture.root;
    write_track(
        &root.join("song.wav"),
        Tags {
            title: Some("Song"),
            ..Default::default()
        },
    );
    // A directory symlink loop must not be followed or counted twice.
    symlink(root, root.join("loop")).unwrap();

    let outside = fixture._dir.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    write_track(
        &outside.join("outside.wav"),
        Tags {
            title: Some("Outside"),
            ..Default::default()
        },
    );
    symlink(&outside, root.join("linked-outside")).unwrap();

    let alias = fixture._dir.path().join("music-alias");
    symlink(root, &alias).unwrap();

    let job = fixture
        .library
        .import_folder(&alias.to_string_lossy())
        .await
        .unwrap();
    assert_eq!(job.status, ImportJobStatus::Completed);
    assert_eq!(job.total, 1);
    assert_eq!(job.imported, 1);
    assert_eq!(job.failed, 0);

    let page = fixture.library.page(request(10, 0)).await.unwrap();
    assert_eq!(page.total, 1);
    let canonical_root = fs::canonicalize(root).unwrap();
    let expected_path = fs::canonicalize(canonical_root.join("song.wav")).unwrap();
    assert_eq!(page.items[0].path, expected_path.to_string_lossy());
    assert_eq!(fixture.library.roots().await.unwrap().len(), 1);

    // Importing through the real path reuses the same root and track.
    let again = fixture
        .library
        .import_folder(&root.to_string_lossy())
        .await
        .unwrap();
    assert_eq!(again.unchanged, 1);
    assert_eq!(again.imported, 0);
    assert_eq!(fixture.library.roots().await.unwrap().len(), 1);
}

#[tokio::test]
async fn corrupt_audio_file_is_reported_without_aborting_import() {
    let fixture = fixture().await;
    let root = &fixture.root;
    write_track(
        &root.join("good.wav"),
        Tags {
            title: Some("Good"),
            ..Default::default()
        },
    );
    write_corrupt(&root.join("broken.mp3"));

    let job = fixture
        .library
        .import_folder(&root.to_string_lossy())
        .await
        .unwrap();
    assert_eq!(job.status, ImportJobStatus::Completed);
    assert_eq!(job.total, 2);
    assert_eq!(job.processed, 2);
    assert_eq!(job.imported, 1);
    assert_eq!(job.failed, 1);

    let page = fixture.library.page(request(10, 0)).await.unwrap();
    assert_eq!(page.total, 1);
    assert_eq!(page.items[0].title, "Good");

    let failed_item: Option<String> = sqlx::query_scalar(
        "SELECT error FROM import_job_items WHERE job_id = ? AND path LIKE '%broken.mp3'",
    )
    .bind(&job.id)
    .fetch_one(&fixture.library.pool)
    .await
    .unwrap();
    assert!(failed_item.unwrap_or_default().contains("metadata"));
}

#[tokio::test]
async fn cancel_persists_pending_items_and_resume_finishes_them() {
    let fixture = fixture().await;
    let root = &fixture.root;
    for name in ["one", "two", "three"] {
        write_track(
            &root.join(format!("{name}.wav")),
            Tags {
                title: Some(name),
                ..Default::default()
            },
        );
    }

    let job = fixture
        .library
        .create_import_job(&root.to_string_lossy())
        .await
        .unwrap();
    assert_eq!(job.status, ImportJobStatus::Pending);
    assert_eq!(job.total, 3);

    assert!(fixture.library.cancel_import(&job.id).await.unwrap());
    let cancelled = fixture.library.run_import_job(&job.id).await.unwrap();
    assert_eq!(cancelled.status, ImportJobStatus::Cancelled);
    assert_eq!(cancelled.processed, 0);
    assert_eq!(fixture.library.page(request(10, 0)).await.unwrap().total, 0);
    let pending: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM import_job_items WHERE job_id = ? AND status = 'pending'",
    )
    .bind(&job.id)
    .fetch_one(&fixture.library.pool)
    .await
    .unwrap();
    assert_eq!(pending, 3);

    let resumed = fixture.library.resume_import(&job.id).await.unwrap();
    assert_eq!(resumed.status, ImportJobStatus::Completed);
    assert_eq!(resumed.processed, 3);
    assert_eq!(resumed.imported, 3);
    assert_eq!(fixture.library.page(request(10, 0)).await.unwrap().total, 3);
    assert!(!fixture.library.cancel_import(&job.id).await.unwrap());
}

#[tokio::test]
async fn reopening_marks_running_job_interrupted_and_resume_completes() {
    let fixture = fixture().await;
    let root = &fixture.root;
    write_track(
        &root.join("one.wav"),
        Tags {
            title: Some("One"),
            ..Default::default()
        },
    );
    let job = fixture
        .library
        .create_import_job(&root.to_string_lossy())
        .await
        .unwrap();
    sqlx::query("UPDATE import_jobs SET status = 'running' WHERE id = ?")
        .bind(&job.id)
        .execute(&fixture.library.pool)
        .await
        .unwrap();
    let db_path = fixture.db_path.clone();
    let artwork_dir = fixture.artwork_dir.clone();
    fixture.library.pool.close().await;

    let (reopened, moved) = open_library(&db_path, &artwork_dir).await.unwrap();
    assert!(moved.is_none());
    let interrupted = reopened.get_job(&job.id).await.unwrap();
    assert_eq!(interrupted.status, ImportJobStatus::Interrupted);
    let resumed = reopened.resume_import(&job.id).await.unwrap();
    assert_eq!(resumed.status, ImportJobStatus::Completed);
    assert_eq!(resumed.imported, 1);
}

#[tokio::test]
async fn paging_search_sort_filter_limits_and_escapes_wildcards() {
    let fixture = fixture().await;
    let root = &fixture.root;
    let tracks = [
        ("a.wav", "Beta 100%", "Shared", "First"),
        ("b.wav", "Beta", "Shared", "First"),
        ("c.wav", "alpha", "Other", "Second"),
        ("d.wav", "Gamma", "Other", "Second"),
        ("e.wav", "beta", "Shared", "First"),
    ];
    for (file, title, artist, album) in tracks {
        write_track(
            &root.join(file),
            Tags {
                title: Some(title),
                artist: Some(artist),
                album: Some(album),
                ..Default::default()
            },
        );
    }
    fixture
        .library
        .import_folder(&root.to_string_lossy())
        .await
        .unwrap();

    let first_page = fixture.library.page(request(2, 0)).await.unwrap();
    assert_eq!(first_page.total, 5);
    assert_eq!(first_page.items.len(), 2);

    let clamped = fixture.library.page(request(1000, 0)).await.unwrap();
    assert!(clamped.items.len() <= super::query::MAX_PAGE_SIZE as usize);
    let zero_limit = fixture.library.page(request(0, 0)).await.unwrap();
    assert_eq!(zero_limit.items.len(), 1);

    let search = fixture
        .library
        .page(LibraryPageRequest {
            search: Some("100%".to_string()),
            ..request(10, 0)
        })
        .await
        .unwrap();
    assert_eq!(search.total, 1);
    assert_eq!(search.items[0].title, "Beta 100%");

    let underscore = fixture
        .library
        .page(LibraryPageRequest {
            search: Some("_".to_string()),
            ..request(10, 0)
        })
        .await
        .unwrap();
    assert_eq!(underscore.total, 0, "LIKE wildcards are escaped");

    let filter_artist = fixture
        .library
        .page(LibraryPageRequest {
            artist: Some("shared".to_string()),
            album: Some("first".to_string()),
            ..request(10, 0)
        })
        .await
        .unwrap();
    assert_eq!(filter_artist.total, 3);

    let desc = fixture
        .library
        .page(LibraryPageRequest {
            sort: Some(LibrarySortColumn::Title),
            direction: Some(LibrarySortDirection::Desc),
            ..request(10, 0)
        })
        .await
        .unwrap();
    let titles: Vec<&str> = desc
        .items
        .iter()
        .map(|track| track.title.as_str())
        .collect();
    assert_eq!(titles, ["Gamma", "Beta 100%", "Beta", "beta", "alpha"]);

    // Equal titles break ties by ascending id even for descending sorts.
    let one = fixture
        .library
        .page(LibraryPageRequest {
            sort: Some(LibrarySortColumn::Artist),
            direction: Some(LibrarySortDirection::Desc),
            ..request(2, 0)
        })
        .await
        .unwrap();
    let two = fixture
        .library
        .page(LibraryPageRequest {
            sort: Some(LibrarySortColumn::Artist),
            direction: Some(LibrarySortDirection::Desc),
            ..request(2, 2)
        })
        .await
        .unwrap();
    let shared: Vec<i64> = one
        .items
        .iter()
        .chain(two.items.iter())
        .filter(|track| track.artist.as_deref() == Some("Shared"))
        .map(|track| track.id)
        .collect();
    assert_eq!(shared.len(), 3);
    assert!(shared.windows(2).all(|pair| pair[0] < pair[1]));

    let root_id = fixture.library.roots().await.unwrap()[0].id;
    let root_filter = fixture
        .library
        .page(LibraryPageRequest {
            root_id: Some(root_id),
            ..request(10, 0)
        })
        .await
        .unwrap();
    assert_eq!(root_filter.total, 5);

    let other_root = fixture
        .library
        .page(LibraryPageRequest {
            root_id: Some(root_id + 1),
            ..request(10, 0)
        })
        .await
        .unwrap();
    assert_eq!(other_root.total, 0);
}

#[tokio::test]
async fn missing_tracks_are_tracked_and_relink_preserves_id_without_touching_files() {
    let fixture = fixture().await;
    let root = &fixture.root;
    let keep = root.join("keep.wav");
    let moved_from = root.join("moved.wav");
    write_track(
        &keep,
        Tags {
            title: Some("Keep"),
            ..Default::default()
        },
    );
    write_track(
        &moved_from,
        Tags {
            title: Some("Moved"),
            artist: Some("Artist"),
            ..Default::default()
        },
    );
    fixture
        .library
        .import_folder(&root.to_string_lossy())
        .await
        .unwrap();
    let before = fixture.library.page(request(10, 0)).await.unwrap();
    let moved_track = before
        .items
        .iter()
        .find(|track| track.title == "Moved")
        .unwrap()
        .clone();
    let original_id = moved_track.id;

    fs::remove_file(&moved_from).unwrap();
    let reimport = fixture
        .library
        .import_folder(&root.to_string_lossy())
        .await
        .unwrap();
    assert_eq!(reimport.status, ImportJobStatus::Completed);
    assert_eq!(reimport.unchanged, 1);

    let stats = fixture.library.stats().await.unwrap();
    assert_eq!(stats.total_tracks, 2);
    assert_eq!(stats.available_tracks, 1);
    assert_eq!(stats.missing_tracks, 1);
    let missing = fixture
        .library
        .page(LibraryPageRequest {
            available: Some(false),
            ..request(10, 0)
        })
        .await
        .unwrap();
    assert_eq!(missing.total, 1);
    assert_eq!(missing.items[0].id, original_id);
    assert!(missing.items[0].unavailable_since.is_some());

    let outside = fixture._dir.path().join("elsewhere.wav");
    write_track(
        &outside,
        Tags {
            title: Some("Outside"),
            ..Default::default()
        },
    );
    assert!(fixture
        .library
        .relink(original_id, &outside.to_string_lossy())
        .await
        .is_err());

    let moved_to = root.join("new-place").join("renamed.wav");
    write_track(
        &moved_to,
        Tags {
            title: Some("Moved"),
            artist: Some("Artist"),
            ..Default::default()
        },
    );
    let bytes_before = fs::read(&moved_to).unwrap();

    let relinked = fixture
        .library
        .relink(original_id, &moved_to.to_string_lossy())
        .await
        .unwrap();
    assert_eq!(relinked.id, original_id);
    assert_eq!(
        relinked.path,
        fs::canonicalize(&moved_to).unwrap().to_string_lossy()
    );
    assert!(relinked.available);
    assert_eq!(relinked.unavailable_since, None);
    assert_eq!(relinked.title, "Moved");
    assert_eq!(relinked.artist.as_deref(), Some("Artist"));
    assert_eq!(fs::read(&moved_to).unwrap(), bytes_before);

    let stats = fixture.library.stats().await.unwrap();
    assert_eq!(stats.missing_tracks, 0);
    assert_eq!(stats.available_tracks, 2);

    let keep_track = fixture
        .library
        .page(request(10, 0))
        .await
        .unwrap()
        .items
        .into_iter()
        .find(|track| track.id != original_id)
        .unwrap();
    assert!(fixture
        .library
        .relink(keep_track.id, &moved_to.to_string_lossy())
        .await
        .is_err());
}

#[test]
fn artwork_cache_caps_image_size_and_total_size_without_evicting_referenced_art() {
    let dir = tempfile::tempdir().unwrap();
    let cache =
        ArtworkCache::with_limits(dir.path().to_path_buf(), 32, 40, Duration::from_secs(60));

    let too_big = [PNG_BYTES, &[0u8; 24]].concat();
    assert!(
        cache.store(&too_big).is_none(),
        "image over 32 bytes skipped"
    );

    let image_a = [PNG_BYTES, &[1, 1]].concat();
    let image_b = [PNG_BYTES, &[2, 2]].concat();
    let image_c = [PNG_BYTES, &[3, 3]].concat();
    let (hash_a, ext_a) = cache.store(&image_a).unwrap();
    let (hash_b, _) = cache.store(&image_b).unwrap();
    let (hash_c, _) = cache.store(&image_c).unwrap();
    assert_eq!(ext_a, "png");
    assert_eq!(
        cache.store(&image_a).unwrap().0,
        hash_a,
        "content addressed"
    );

    let old = SystemTime::now() - Duration::from_secs(3600);
    let mid = SystemTime::now() - Duration::from_secs(1800);
    let new = SystemTime::now() - Duration::from_secs(60);
    set_mtime(&cache.path(&hash_a, "png"), old);
    set_mtime(&cache.path(&hash_b, "png"), mid);
    set_mtime(&cache.path(&hash_c, "png"), new);

    let mut referenced = HashSet::new();
    referenced.insert(hash_c.clone());
    let removed = cache
        .prune(&referenced, SystemTime::now())
        .expect("prune works");
    assert_eq!(removed, 1);
    assert!(!cache.path(&hash_a, "png").exists());
    assert!(cache.path(&hash_b, "png").exists());
    assert!(cache.path(&hash_c, "png").exists());

    // A tiny cap still never evicts referenced artwork.
    let small = ArtworkCache::with_limits(dir.path().to_path_buf(), 32, 5, Duration::from_secs(60));
    let removed = small.prune(&referenced, SystemTime::now()).unwrap();
    assert_eq!(removed, 1);
    assert!(!small.path(&hash_b, "png").exists());
    assert!(small.path(&hash_c, "png").exists());
}

fn set_mtime(path: &Path, time: SystemTime) {
    let file = fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_times(fs::FileTimes::new().set_modified(time))
        .unwrap();
}

#[tokio::test]
async fn corrupt_library_database_is_quarantined_and_newer_schema_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("databases").join("library.db");
    let artwork_dir = dir.path().join("artwork");
    fs::create_dir_all(db_path.parent().unwrap()).unwrap();
    let original = b"not a sqlite database";
    fs::write(&db_path, original).unwrap();

    let (library, moved) = open_library(&db_path, &artwork_dir).await.unwrap();
    let moved = moved.expect("corrupt database is moved aside");
    assert_eq!(fs::read(&moved).unwrap(), original);
    assert_eq!(library.page(request(10, 0)).await.unwrap().total, 0);

    sqlx::query(
        "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) \
         VALUES (99999, 'future', 1, x'00', 0)",
    )
    .execute(&library.pool)
    .await
    .unwrap();
    library.pool.close().await;

    assert!(
        open_library(&db_path, &artwork_dir).await.is_err(),
        "newer schema is an error, not corruption"
    );
    assert!(db_path.exists(), "newer database stays in place");
    let offenders = fs::read_dir(db_path.parent().unwrap())
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .contains("library.db.corrupt")
        })
        .count();
    assert_eq!(offenders, 1, "only the earlier corrupt copy exists");
}
