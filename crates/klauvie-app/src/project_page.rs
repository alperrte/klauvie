//! Klauvie's own pages on the web. The UI names a page and never sends an address, so nothing it
//! shows can lead anywhere else.

use serde::Deserialize;

use crate::AppError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProjectPage {
    Repository,
    ReleaseNotes,
    /// The form for a new issue, empty: nothing about this computer is filled in.
    NewIssue,
}

impl ProjectPage {
    #[cfg_attr(not(windows), allow(dead_code))]
    fn address(self) -> &'static str {
        match self {
            Self::Repository => "https://github.com/alperrte/klauvie",
            Self::ReleaseNotes => "https://github.com/alperrte/klauvie/releases",
            Self::NewIssue => "https://github.com/alperrte/klauvie/issues/new",
        }
    }
}

/// Hands the page to Windows, which opens it in the user's browser. No shell is involved.
#[cfg(windows)]
pub fn open_project_page(page: ProjectPage) -> Result<(), AppError> {
    std::process::Command::new(crate::folder::windows_directory().join("explorer.exe"))
        .arg(page.address())
        .spawn()
        .map(drop)
        .map_err(|_| AppError::PageNotOpened)
}

#[cfg(not(windows))]
pub fn open_project_page(_page: ProjectPage) -> Result<(), AppError> {
    Err(AppError::PageNotOpened)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ui_can_only_name_a_known_page() {
        let named = |json: &str| serde_json::from_str::<ProjectPage>(json);
        for (name, page) in [
            ("repository", ProjectPage::Repository),
            ("releaseNotes", ProjectPage::ReleaseNotes),
            ("newIssue", ProjectPage::NewIssue),
        ] {
            assert_eq!(named(&format!("\"{name}\"")).unwrap(), page);
            // Explorer would read a comma as the end of the address.
            let address = page.address();
            assert!(address.starts_with("https://github.com/alperrte/klauvie"));
            assert!(!address.contains([',', '?', '"', ' ']));
        }
        assert!(named("\"https://example.com\"").is_err());
    }
}
