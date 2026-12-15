//! A zip's central directory as it is stored: one record per entry, with its numbers taken out of
//! the zip64 field where they are there.
//!
//! The `zip` crate reads archives, but hands out neither the bytes of a record nor a way to write
//! one back unchanged. Both are needed where an entry only moves: reading a split zip as one file
//! ([`super::split`]) points every record somewhere else and leaves the rest of it alone. Listing a
//! zip needs the bytes for the exact dates, which the crate only gives once it has also read the
//! entry's local header ([`super::contents`]).

use super::ArchiveError;
use std::borrow::Cow;
use std::io::{self, Read, Seek, SeekFrom};

/// Start of a central directory entry, and its fixed length.
pub(super) const CDFH_SIG: u32 = 0x0201_4b50;
pub(super) const CDFH_LEN: usize = 46;
/// The zip64 extra field's id.
pub(super) const ZIP64_EXTRA_ID: u16 = 1;
/// "Version needed to extract" of an entry with a zip64 field (4.5).
const ZIP64_VERSION: u16 = 45;

pub(super) fn array_at<const N: usize>(bytes: &[u8], at: usize) -> Option<[u8; N]> {
    bytes.get(at..at.checked_add(N)?)?.try_into().ok()
}

/// Little-endian reads; 0 past the end, so callers check the length first.
pub(super) fn le16(bytes: &[u8], at: usize) -> u16 {
    array_at(bytes, at).map_or(0, u16::from_le_bytes)
}

pub(super) fn le32(bytes: &[u8], at: usize) -> u32 {
    array_at(bytes, at).map_or(0, u32::from_le_bytes)
}

pub(super) fn le64(bytes: &[u8], at: usize) -> u64 {
    array_at(bytes, at).map_or(0, u64::from_le_bytes)
}

pub(super) fn corrupt(why: &'static str) -> ArchiveError {
    ArchiveError::CorruptZip {
        source: zip::result::ZipError::InvalidArchive(Cow::Borrowed(why)),
    }
}

fn bad_entry() -> ArchiveError {
    corrupt("bad central directory entry")
}

/// Reads fields off the front of a zip64 extra field.
struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], ArchiveError> {
        let (head, rest) = self
            .0
            .split_at_checked(n)
            .ok_or_else(|| corrupt("zip64 field cut short"))?;
        self.0 = rest;
        Ok(head)
    }
}

/// Splits an extra field block into its zip64 field (the data, without the header) and every
/// other field, as they were.
fn split_extra(extra: &[u8]) -> Result<(Option<&[u8]>, Vec<u8>), ArchiveError> {
    let mut zip64 = None;
    let mut others = Vec::new();
    let mut at = 0;
    while at < extra.len() {
        let size = usize::from(le16(extra, at + 2));
        let field = extra
            .get(at..at + 4 + size)
            .ok_or_else(|| corrupt("extra field cut short"))?;
        if le16(field, 0) == ZIP64_EXTRA_ID && zip64.is_none() {
            zip64 = field.get(4..);
        } else {
            others.extend_from_slice(field);
        }
        at += 4 + size;
    }
    Ok((zip64, others))
}

/// One entry of a central directory.
pub(super) struct Central<'a> {
    /// The fixed part, as it was.
    head: [u8; CDFH_LEN],
    name: Cow<'a, [u8]>,
    extra: Cow<'a, [u8]>,
    comment: Cow<'a, [u8]>,
    size: u64,
    /// Compressed size.
    packed: u64,
    /// Where the local header is on its disk.
    pub(super) offset: u64,
    pub(super) disk: u64,
    /// One of the numbers was in the zip64 field, which is then written anew.
    wide: bool,
}

impl<'a> Central<'a> {
    /// The entry at `at` in the directory `cd`, and where the next one begins.
    pub(super) fn at(cd: &'a [u8], at: usize) -> Result<(Self, usize), ArchiveError> {
        let head: [u8; CDFH_LEN] = array_at(cd, at)
            .filter(|head: &[u8; CDFH_LEN]| le32(head, 0) == CDFH_SIG)
            .ok_or_else(bad_entry)?;
        let name_at = at + CDFH_LEN;
        let extra_at = name_at + usize::from(le16(&head, 28));
        let comment_at = extra_at + usize::from(le16(&head, 30));
        let next = comment_at + usize::from(le16(&head, 32));
        let field = |from: usize, to: usize| cd.get(from..to).ok_or_else(bad_entry);
        let extra = field(extra_at, comment_at)?;

        let (packed, size) = (le32(&head, 20), le32(&head, 24));
        let (disk, offset) = (le16(&head, 34), le32(&head, 42));
        let wide = packed == u32::MAX || size == u32::MAX || offset == u32::MAX || disk == u16::MAX;
        let mut entry = Self {
            head,
            name: Cow::Borrowed(field(name_at, extra_at)?),
            extra: Cow::Borrowed(extra),
            comment: Cow::Borrowed(field(comment_at, next)?),
            size: u64::from(size),
            packed: u64::from(packed),
            offset: u64::from(offset),
            disk: u64::from(disk),
            wide,
        };
        if wide {
            // Only the numbers that don't fit are in there, in this order.
            let mut fields = Fields(split_extra(extra)?.0.ok_or_else(bad_entry)?);
            if size == u32::MAX {
                entry.size = le64(fields.take(8)?, 0);
            }
            if packed == u32::MAX {
                entry.packed = le64(fields.take(8)?, 0);
            }
            if offset == u32::MAX {
                entry.offset = le64(fields.take(8)?, 0);
            }
            if disk == u16::MAX {
                entry.disk = u64::from(le32(fields.take(4)?, 0));
            }
        }
        Ok((entry, next))
    }

    /// Appends the entry to the directory `out`, its local header now at `offset` of a zip on one
    /// disk. The rest stays as it was; the offset goes into a zip64 field when it doesn't fit 32
    /// bits.
    pub(super) fn write(&self, offset: u64, out: &mut Vec<u8>) -> Result<(), ArchiveError> {
        let far = offset >= u64::from(u32::MAX);
        let mut head = self.head;
        let extra: Cow<'_, [u8]> = if far || self.wide {
            let others = split_extra(&self.extra)?.1;
            let mut zip64 = Vec::new();
            // The sizes stay where they are now.
            if le32(&head, 24) == u32::MAX {
                zip64.extend_from_slice(&self.size.to_le_bytes());
            }
            if le32(&head, 20) == u32::MAX {
                zip64.extend_from_slice(&self.packed.to_le_bytes());
            }
            if far {
                zip64.extend_from_slice(&offset.to_le_bytes());
                let version = le16(&head, 6).max(ZIP64_VERSION);
                head[6..8].copy_from_slice(&version.to_le_bytes());
            }
            let mut rebuilt = Vec::with_capacity(others.len() + 4 + zip64.len());
            if !zip64.is_empty() {
                rebuilt.extend_from_slice(&ZIP64_EXTRA_ID.to_le_bytes());
                let len = u16::try_from(zip64.len()).ok().ok_or_else(bad_entry)?;
                rebuilt.extend_from_slice(&len.to_le_bytes());
                rebuilt.extend_from_slice(&zip64);
            }
            rebuilt.extend_from_slice(&others);
            Cow::Owned(rebuilt)
        } else {
            Cow::Borrowed(&self.extra)
        };
        for (at, field) in [(28, &self.name), (30, &extra), (32, &self.comment)] {
            let len = u16::try_from(field.len()).ok().ok_or_else(bad_entry)?;
            head[at..at + 2].copy_from_slice(&len.to_le_bytes());
        }
        head[34..36].copy_from_slice(&0u16.to_le_bytes());
        let offset = u32::try_from(offset).unwrap_or(u32::MAX);
        head[42..46].copy_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&head);
        out.extend_from_slice(&self.name);
        out.extend_from_slice(&extra);
        out.extend_from_slice(&self.comment);
        Ok(())
    }
}

/// The end of a zip, from its central directory on, as stored.
pub(super) struct Tail {
    /// Where in the file it begins.
    start: u64,
    bytes: Vec<u8>,
}

impl Tail {
    /// Reads from the central directory, which begins at `start`, to the end.
    pub(super) fn read(reader: &mut (impl Read + Seek), start: u64) -> io::Result<Self> {
        reader.seek(SeekFrom::Start(start))?;
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes)?;
        Ok(Self { start, bytes })
    }

    /// How many entries the directory has, those that a later one of the same name replaces
    /// included (the `zip` crate leaves them out).
    pub(super) fn count(&self) -> usize {
        let mut count = 0;
        let mut at = 0;
        while let Ok((_, next)) = Central::at(&self.bytes, at) {
            count += 1;
            at = next;
        }
        count
    }

    /// The extra fields of the entry whose record is at `at` in the file; empty when there is none.
    pub(super) fn extra(&self, at: u64) -> &[u8] {
        let extra = || {
            let at = usize::try_from(at.checked_sub(self.start)?).ok()?;
            let head: [u8; CDFH_LEN] = array_at(&self.bytes, at)?;
            let from = at + CDFH_LEN + usize::from(le16(&head, 28));
            self.bytes.get(from..from + usize::from(le16(&head, 30)))
        };
        extra().unwrap_or_default()
    }
}
