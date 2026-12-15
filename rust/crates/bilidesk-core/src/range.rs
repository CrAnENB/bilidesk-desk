//! Byte range bookkeeping for the playback cache proxy + HTTP Range parsing.
//! Ported from `Helpers/ByteRangeSet.cs` and `Helpers/HttpRangeHeader.cs`.

/// Sorted, merged set of cached byte ranges `[start, end)`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ByteRangeSet {
    ranges: Vec<(i64, i64)>,
}

/// Parsed single-range `Range` header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedRange {
    /// Inclusive start offset.
    pub start: i64,
    /// Inclusive end offset; `-1` means "until EOF" (unknown total).
    pub end_inclusive: i64,
    /// Suffix length for `bytes=-N`, otherwise `None`.
    pub suffix_length: Option<i64>,
}

impl ByteRangeSet {
    pub fn new() -> Self {
        Self::default()
    }

    /// Total cached bytes across all ranges.
    pub fn cached_bytes(&self) -> i64 {
        self.ranges.iter().map(|(s, e)| e - s).sum()
    }

    /// Insert `[start, end)`; non-positive ranges are ignored. Overlapping,
    /// adjacent, and bridging ranges are merged.
    pub fn add(&mut self, start: i64, end: i64) {
        if end <= start {
            return;
        }
        let mut i = 0;
        while i < self.ranges.len() && self.ranges[i].1 < start {
            i += 1;
        }
        let mut ns = start;
        let mut ne = end;
        let mut j = i;
        while j < self.ranges.len() && self.ranges[j].0 <= ne {
            ns = ns.min(self.ranges[j].0);
            ne = ne.max(self.ranges[j].1);
            j += 1;
        }
        self.ranges.splice(i..j, [(ns, ne)]);
    }

    /// Whether `[start, end)` is fully covered. Empty ranges are trivially covered.
    pub fn is_covered(&self, start: i64, end: i64) -> bool {
        if end <= start {
            return true;
        }
        for &(s, e) in &self.ranges {
            if s <= start && end <= e {
                return true;
            }
            if s > start {
                break;
            }
        }
        false
    }

    /// End (exclusive) of the contiguous cached run starting at `pos`; returns `pos`
    /// itself when `pos` is not covered (i.e. a gap starts here).
    pub fn contiguous_end_from(&self, pos: i64) -> i64 {
        for &(s, e) in &self.ranges {
            if s <= pos && pos < e {
                return e;
            }
            if s > pos {
                break;
            }
        }
        pos
    }

    /// Start of the next cached range strictly after `pos`, or `i64::MAX`.
    pub fn next_cached_start(&self, pos: i64) -> i64 {
        for &(s, _) in &self.ranges {
            if s > pos {
                return s;
            }
        }
        i64::MAX
    }

    pub fn clear(&mut self) {
        self.ranges.clear();
    }

    pub fn snapshot(&self) -> Vec<(i64, i64)> {
        self.ranges.clone()
    }
}

/// Parse a single-range `Range` header (`bytes=0-`, `bytes=100-199`, `bytes=-500`).
/// Multi-range and malformed values return `None`. `total <= 0` means unknown length.
pub fn try_parse_range(header: &str, total: i64) -> Option<ParsedRange> {
    if header.trim().is_empty() {
        return None;
    }
    let h = header.trim();
    let unit = "bytes=";
    if h.len() < unit.len() || !h[..unit.len()].eq_ignore_ascii_case(unit) {
        return None;
    }
    let spec = h[unit.len()..].trim();
    if spec.is_empty() || spec.contains(',') {
        return None;
    }
    let dash = spec.find('-')?;
    let left = spec[..dash].trim();
    let right = spec[dash + 1..].trim();

    if left.is_empty() {
        let n: i64 = right.parse().ok()?;
        if n <= 0 || total <= 0 {
            return None;
        }
        let start = (total - n).max(0);
        let end_inclusive = total - 1;
        if start > end_inclusive {
            return None;
        }
        return Some(ParsedRange {
            start,
            end_inclusive,
            suffix_length: Some(n),
        });
    }

    let start: i64 = left.parse().ok()?;
    if start < 0 {
        return None;
    }
    if right.is_empty() {
        let end_inclusive = if total > 0 { total - 1 } else { -1 };
        if total > 0 && start > end_inclusive {
            return None;
        }
        return Some(ParsedRange {
            start,
            end_inclusive,
            suffix_length: None,
        });
    }
    let mut end_inclusive: i64 = right.parse().ok()?;
    if end_inclusive < start {
        return None;
    }
    if total > 0 && end_inclusive > total - 1 {
        end_inclusive = total - 1;
    }
    Some(ParsedRange {
        start,
        end_inclusive,
        suffix_length: None,
    })
}

/// Format a `Content-Range` value; `total <= 0` renders `/*`.
pub fn format_content_range(start: i64, end_inclusive: i64, total: i64) -> String {
    if total > 0 {
        format!("bytes {start}-{end_inclusive}/{total}")
    } else {
        format!("bytes {start}-{end_inclusive}/*")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- ByteRangeSetTests ----

    #[test]
    fn empty_set_covers_nothing() {
        let set = ByteRangeSet::new();
        assert_eq!(set.cached_bytes(), 0);
        assert!(!set.is_covered(0, 10));
        assert_eq!(set.contiguous_end_from(0), 0);
        assert_eq!(set.contiguous_end_from(5), 5);
    }

    #[test]
    fn single_range_queries() {
        let mut set = ByteRangeSet::new();
        set.add(0, 10);
        assert_eq!(set.cached_bytes(), 10);
        assert!(set.is_covered(0, 10));
        assert!(set.is_covered(0, 5));
        assert!(set.is_covered(5, 10));
        assert!(!set.is_covered(0, 11));
        assert_eq!(set.contiguous_end_from(0), 10);
        assert_eq!(set.contiguous_end_from(5), 10);
        assert_eq!(set.contiguous_end_from(10), 10);
    }

    #[test]
    fn adjacent_and_overlapping_merge() {
        let mut set = ByteRangeSet::new();
        set.add(0, 10);
        set.add(10, 20);
        assert_eq!(set.cached_bytes(), 20);
        assert_eq!(set.snapshot(), vec![(0, 20)]);

        let mut set = ByteRangeSet::new();
        set.add(0, 20);
        set.add(5, 15);
        assert_eq!(set.cached_bytes(), 20);
        assert_eq!(set.snapshot(), vec![(0, 20)]);

        let mut set = ByteRangeSet::new();
        set.add(0, 10);
        set.add(5, 25);
        assert_eq!(set.cached_bytes(), 25);
        assert_eq!(set.snapshot(), vec![(0, 25)]);
    }

    #[test]
    fn disjoint_ranges_and_bridging() {
        let mut set = ByteRangeSet::new();
        set.add(0, 30);
        set.add(40, 50);
        assert_eq!(set.cached_bytes(), 40);
        assert_eq!(set.snapshot().len(), 2);
        assert!(!set.is_covered(30, 40));
        assert_eq!(set.contiguous_end_from(25), 30);
        assert_eq!(set.contiguous_end_from(30), 30);
        assert_eq!(set.contiguous_end_from(40), 50);
        assert_eq!(set.next_cached_start(30), 40);
        assert_eq!(set.next_cached_start(50), i64::MAX);

        set.add(30, 40);
        assert_eq!(set.cached_bytes(), 50);
        assert_eq!(set.snapshot(), vec![(0, 50)]);
        assert!(set.is_covered(0, 50));
    }

    #[test]
    fn insert_before_keeps_sorted_and_ignores_nonpositive() {
        let mut set = ByteRangeSet::new();
        set.add(100, 200);
        set.add(0, 50);
        assert_eq!(set.snapshot(), vec![(0, 50), (100, 200)]);
        set.add(10, 10);
        set.add(20, 10);
        assert_eq!(set.cached_bytes(), 150);
        set.clear();
        assert_eq!(set.cached_bytes(), 0);
    }

    #[test]
    fn empty_range_is_covered() {
        let set = ByteRangeSet::new();
        assert!(set.is_covered(5, 5));
        assert!(set.is_covered(9, 3));
    }

    // ---- HttpRangeHeaderTests ----

    #[test]
    fn range_parse_valid() {
        for (header, total, s, e, suffix) in [
            ("bytes=0-", 1000, 0, 999, None),
            ("bytes=100-199", 1000, 100, 199, None),
            ("bytes=900-", 1000, 900, 999, None),
            ("bytes=900-2000", 1000, 900, 999, None),
            ("BYTES=0-0", 1000, 0, 0, None),
        ] {
            let p = try_parse_range(header, total).unwrap_or_else(|| panic!("{header}"));
            assert_eq!((p.start, p.end_inclusive, p.suffix_length), (s, e, suffix), "{header}");
        }
        let p = try_parse_range("bytes=-500", 1000).unwrap();
        assert_eq!((p.start, p.end_inclusive, p.suffix_length), (500, 999, Some(500)));
        let p = try_parse_range("bytes=-5000", 1000).unwrap();
        assert_eq!((p.start, p.end_inclusive), (0, 999));
    }

    #[test]
    fn range_parse_invalid() {
        for header in [
            "", "   ", "bytes=", "bytes=abc", "bytes=5", "bytes=9-5", "bytes=0-1,3-4", "-500",
        ] {
            assert!(try_parse_range(header, 1000).is_none(), "header={header}");
        }
    }

    #[test]
    fn range_parse_unknown_total() {
        let p = try_parse_range("bytes=0-", 0).unwrap();
        assert_eq!((p.start, p.end_inclusive), (0, -1));
        let p = try_parse_range("bytes=100-199", 0).unwrap();
        assert_eq!((p.start, p.end_inclusive), (100, 199));
        assert!(try_parse_range("bytes=-500", 0).is_none());
    }

    #[test]
    fn content_range_format() {
        assert_eq!(format_content_range(0, 999, 1000), "bytes 0-999/1000");
        assert_eq!(format_content_range(100, 199, 1000), "bytes 100-199/1000");
        assert_eq!(format_content_range(0, 0, 0), "bytes 0-0/*");
    }
}
