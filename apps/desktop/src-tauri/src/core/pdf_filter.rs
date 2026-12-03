//! Pure PDF detection, temp-download filtering, path exclusion, and size guard rules.

use crate::config::MAX_UPLOAD_BYTES;
use std::path::Path;

pub const PDF_MAGIC_HEADER: &[u8; 5] = b"%PDF-";
pub const QUARANTINE_DIR_NAME: &str = ".charon-quarantine";
pub const QUARANTINE_EXTENSION: &str = "quarantine";

const TEMP_DOWNLOAD_EXTENSIONS: &[&str] = &[
    "crdownload",
    "part",
    "download",
    "tmp",
    "opdownload",
    "filepart",
    "quarantine",
];

const IGNORED_PATH_SEGMENTS: &[&str] = &[
    ".charon-quarantine",
    ".git",
    "node_modules",
    "target",
    "Library",
    "AppData",
    ".cache",
    ".Trash",
    "__pycache__",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterVerdict {
    Accept,
    Ignore,
    RejectTooLarge { size: u64, limit: u64 },
}

pub fn has_pdf_magic(header: &[u8]) -> bool {
    header.len() >= PDF_MAGIC_HEADER.len() && &header[..PDF_MAGIC_HEADER.len()] == PDF_MAGIC_HEADER
}

pub fn has_pdf_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("pdf"))
        .unwrap_or(false)
}

pub fn is_temporary_download(path: &Path) -> bool {
    let ext_is_temp = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| {
            TEMP_DOWNLOAD_EXTENSIONS
                .iter()
                .any(|candidate| ext.eq_ignore_ascii_case(candidate))
        })
        .unwrap_or(false);

    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    ext_is_temp || file_name.starts_with('.') || file_name.ends_with(".meta.json")
}

pub fn is_ignored_path(path: &Path) -> bool {
    path.components().any(|component| {
        component
            .as_os_str()
            .to_str()
            .map(|seg| IGNORED_PATH_SEGMENTS.contains(&seg))
            .unwrap_or(false)
    })
}

pub fn evaluate_candidate(path: &Path, header: &[u8], file_size: u64) -> FilterVerdict {
    if is_ignored_path(path) || is_temporary_download(path) {
        return FilterVerdict::Ignore;
    }

    if !has_pdf_magic(header) && !has_pdf_extension(path) {
        return FilterVerdict::Ignore;
    }

    if file_size == 0 {
        return FilterVerdict::Ignore;
    }

    if file_size > MAX_UPLOAD_BYTES {
        return FilterVerdict::RejectTooLarge {
            size: file_size,
            limit: MAX_UPLOAD_BYTES,
        };
    }

    FilterVerdict::Accept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_real_pdf_and_disguised_pdf_magic_header() {
        assert_eq!(
            evaluate_candidate(
                Path::new("/Users/alice/Downloads/invoice.pdf"),
                b"%PDF-1.7",
                4096
            ),
            FilterVerdict::Accept
        );
        assert_eq!(
            evaluate_candidate(
                Path::new("/Users/alice/Desktop/renamed.bin"),
                b"%PDF-1.4\n",
                1024
            ),
            FilterVerdict::Accept
        );
    }

    #[test]
    fn ignores_browser_temp_files_quarantine_and_non_pdfs() {
        assert_eq!(
            evaluate_candidate(
                Path::new("/Users/alice/Downloads/a.pdf.crdownload"),
                b"%PDF-1.7",
                512
            ),
            FilterVerdict::Ignore
        );
        assert_eq!(
            evaluate_candidate(
                Path::new("/Users/alice/Downloads/.charon-quarantine/x.pdf"),
                b"%PDF-1.7",
                512
            ),
            FilterVerdict::Ignore
        );
        assert_eq!(
            evaluate_candidate(Path::new("/Users/alice/Downloads/notes.txt"), b"hello", 512),
            FilterVerdict::Ignore
        );
        assert_eq!(
            evaluate_candidate(
                Path::new("/Users/alice/repo/.git/invoice.pdf"),
                b"%PDF-1.7",
                512
            ),
            FilterVerdict::Ignore
        );
    }

    #[test]
    fn rejects_pdfs_exceeding_max_upload_limit() {
        let oversized = MAX_UPLOAD_BYTES + 1;
        assert_eq!(
            evaluate_candidate(
                Path::new("/Users/alice/Downloads/huge.pdf"),
                b"%PDF-1.7",
                oversized
            ),
            FilterVerdict::RejectTooLarge {
                size: oversized,
                limit: MAX_UPLOAD_BYTES,
            }
        );
    }
}
