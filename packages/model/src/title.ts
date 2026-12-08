const REMASTER_DASH =
  /[-–—]\s*(?:\d{4}\s+)?remaster(?:ed)?(?:\s+\d{4})?(?:\s+version)?\s*$/i;
const REMASTER_PAREN =
  /\((?:\d{4}\s+)?remaster(?:ed)?(?:\s+\d{4})?(?:\s+version)?\)\s*$/i;

/**
 * Drop a trailing remaster marker for display. The stored title stays intact
 * so search, matching and stream resolution still see the original.
 */
export const cleanTitle = (title: string | undefined): string => {
  if (!title) {
    return '';
  }
  let next = title.replace(REMASTER_PAREN, '').replace(REMASTER_DASH, '');
  next = next.trim();
  return next || title;
};
