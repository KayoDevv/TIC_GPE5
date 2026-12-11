//! Pure parsers for OS internet-download tags and browser download-directory configs.

use serde_json::Value;
use std::path::PathBuf;

const INTERNET_ZONE_ID: &str = "3";
const RESTRICTED_ZONE_ID: &str = "4";
const FIREFOX_DIR_PREFIX: &str = "user_pref(\"browser.download.dir\",";

pub fn is_internet_zone_identifier(contents: &str) -> bool {
    for line in contents.lines() {
        let trimmed = line.trim();
        if let Some(value) = trimmed.strip_prefix("ZoneId=") {
            let zone = value.trim();
            return zone == INTERNET_ZONE_ID || zone == RESTRICTED_ZONE_ID;
        }
    }
    false
}

pub fn parse_chromium_download_dir(preferences_json: &str) -> Option<PathBuf> {
    let parsed: Value = serde_json::from_str(preferences_json).ok()?;
    let raw = parsed
        .get("download")?
        .get("default_directory")?
        .as_str()?
        .trim();

    if raw.is_empty() {
        return None;
    }

    Some(PathBuf::from(raw))
}

pub fn parse_firefox_download_dir(prefs_js: &str) -> Option<PathBuf> {
    for line in prefs_js.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix(FIREFOX_DIR_PREFIX) else {
            continue;
        };

        let value = rest.trim().trim_end_matches(");").trim();
        let unquoted = value.strip_prefix('"')?.strip_suffix('"')?;
        let unescaped = unquoted.replace("\\\\", "\\");
        if !unescaped.is_empty() {
            return Some(PathBuf::from(unescaped));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_internet_and_restricted_zone_identifiers() {
        let internet = "[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=https://mail.google.com/a.pdf\r\n";
        let local = "[ZoneTransfer]\r\nZoneId=0\r\n";
        let intranet = "[ZoneTransfer]\nZoneId=1\n";
        let trusted = "[ZoneTransfer]\nZoneId=2\n";
        let restricted = "[ZoneTransfer]\nZoneId=4\n";

        assert!(is_internet_zone_identifier(internet));
        assert!(is_internet_zone_identifier(restricted));
        assert!(!is_internet_zone_identifier(local));
        assert!(!is_internet_zone_identifier(intranet));
        assert!(!is_internet_zone_identifier(trusted));
        assert!(!is_internet_zone_identifier(""));
    }

    #[test]
    fn extracts_custom_download_dir_from_chromium_preferences() {
        let json = r#"{"download":{"default_directory":"/Users/alice/Work/PDFs"}}"#;
        let blank = r#"{"download":{"default_directory":"   "}}"#;
        assert_eq!(
            parse_chromium_download_dir(json),
            Some(PathBuf::from("/Users/alice/Work/PDFs"))
        );
        assert_eq!(parse_chromium_download_dir(blank), None);
        assert_eq!(parse_chromium_download_dir("{not-json"), None);
        assert_eq!(parse_chromium_download_dir("{}"), None);
    }

    #[test]
    fn extracts_custom_download_dir_from_firefox_prefs_js() {
        let unix_prefs = r#"
            user_pref("browser.download.folderList", 2);
            user_pref("browser.download.dir", "/home/alice/Invoices");
        "#;
        let win_prefs = r#"user_pref("browser.download.dir", "D:\\Downloads\\PDFs");"#;
        assert_eq!(
            parse_firefox_download_dir(unix_prefs),
            Some(PathBuf::from("/home/alice/Invoices"))
        );
        assert_eq!(
            parse_firefox_download_dir(win_prefs),
            Some(PathBuf::from(r"D:\Downloads\PDFs"))
        );
        assert_eq!(parse_firefox_download_dir(""), None);
    }
}
