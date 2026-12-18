use sqlx::sqlite::{Sqlite, SqlitePool};
use sqlx::QueryBuilder;

use super::changes::current_version;
use super::types::{
    LibraryPage, LibraryPageRequest, LibrarySortColumn, LibrarySortDirection, LibraryTrack,
};

pub const MAX_PAGE_SIZE: i64 = 200;
const TRACK_COLUMNS: &str = "id, root_id, path, file_name, title, artist, album, duration_ms, \
    track_no, format, file_size, modified_ms, artwork_hash, available, unavailable_since, \
    indexed_at, updated_at";

pub async fn page(pool: &SqlitePool, request: LibraryPageRequest) -> Result<LibraryPage, String> {
    let limit = request.limit.clamp(1, MAX_PAGE_SIZE);
    let offset = request.offset.max(0);
    let search = request
        .search
        .as_deref()
        .map(str::trim)
        .filter(|query| !query.is_empty())
        .map(|query| format!("%{}%", escape_like(query)));
    let artist = request
        .artist
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let album = request
        .album
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());

    let mut count = QueryBuilder::<Sqlite>::new("SELECT COUNT(*) FROM tracks");
    push_filters(&mut count, &request, search.as_deref(), artist, album);

    let total: i64 = count
        .build_query_scalar()
        .fetch_one(pool)
        .await
        .map_err(|err| format!("Failed to count library tracks: {err}"))?;

    let sort = request.sort.unwrap_or(LibrarySortColumn::Title);
    let direction = request.direction.unwrap_or(LibrarySortDirection::Asc);
    let mut items_query =
        QueryBuilder::<Sqlite>::new(format!("SELECT {TRACK_COLUMNS} FROM tracks"));
    push_filters(&mut items_query, &request, search.as_deref(), artist, album);
    items_query
        .push(" ORDER BY ")
        .push(order_expression(sort))
        .push(" ")
        .push(direction_sql(direction))
        .push(", id ASC LIMIT ")
        .push_bind(limit)
        .push(" OFFSET ")
        .push_bind(offset);

    let items = items_query
        .build_query_as::<LibraryTrack>()
        .fetch_all(pool)
        .await
        .map_err(|err| format!("Failed to query library tracks: {err}"))?;

    let version = current_version(pool).await?;
    Ok(LibraryPage {
        items,
        total,
        version,
    })
}

fn push_filters(
    builder: &mut QueryBuilder<Sqlite>,
    request: &LibraryPageRequest,
    search: Option<&str>,
    artist: Option<&str>,
    album: Option<&str>,
) {
    let mut has_where = false;
    let mut begin_clause = |builder: &mut QueryBuilder<Sqlite>| {
        builder.push(if has_where { " AND " } else { " WHERE " });
        has_where = true;
    };

    if let Some(search) = search {
        begin_clause(builder);
        builder
            .push("(title LIKE ")
            .push_bind(search)
            .push(" ESCAPE '\\' COLLATE NOCASE OR COALESCE(artist, '') LIKE ")
            .push_bind(search)
            .push(" ESCAPE '\\' COLLATE NOCASE OR COALESCE(album, '') LIKE ")
            .push_bind(search)
            .push(" ESCAPE '\\' COLLATE NOCASE OR file_name LIKE ")
            .push_bind(search)
            .push(" ESCAPE '\\' COLLATE NOCASE)");
    }
    if let Some(root_id) = request.root_id {
        begin_clause(builder);
        builder.push("root_id = ").push_bind(root_id);
    }
    if let Some(available) = request.available {
        begin_clause(builder);
        builder.push("available = ").push_bind(available);
    }
    if let Some(artist) = artist {
        begin_clause(builder);
        builder
            .push("artist = ")
            .push_bind(artist)
            .push(" COLLATE NOCASE");
    }
    if let Some(album) = album {
        begin_clause(builder);
        builder
            .push("album = ")
            .push_bind(album)
            .push(" COLLATE NOCASE");
    }
}

fn order_expression(sort: LibrarySortColumn) -> &'static str {
    match sort {
        LibrarySortColumn::Title => "title COLLATE NOCASE",
        LibrarySortColumn::Artist => "COALESCE(artist, '') COLLATE NOCASE",
        LibrarySortColumn::Album => "COALESCE(album, '') COLLATE NOCASE",
        LibrarySortColumn::Duration => "COALESCE(duration_ms, 0)",
        LibrarySortColumn::Added => "indexed_at",
        LibrarySortColumn::Track => "COALESCE(track_no, 0)",
        LibrarySortColumn::FileName => "file_name COLLATE NOCASE",
    }
}

fn direction_sql(direction: LibrarySortDirection) -> &'static str {
    match direction {
        LibrarySortDirection::Asc => "ASC",
        LibrarySortDirection::Desc => "DESC",
    }
}

pub fn escape_like(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '%' => escaped.push_str("\\%"),
            '_' => escaped.push_str("\\_"),
            other => escaped.push(other),
        }
    }
    escaped
}
