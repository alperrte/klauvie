//! Display name for a workspace. The value comes from a hook and is untrusted: it is only
//! split as text. Nothing here touches the file system.

/// Returns the last folder name of a Windows or POSIX style path.
///
/// Trailing separators are ignored, a bare drive keeps its colon (`C:`) and verbatim
/// prefixes (`\\?\`) are skipped. Returns `None` when no name remains.
pub fn project_name(workspace: &str) -> Option<String> {
    let trimmed = workspace.trim_end_matches(['\\', '/']);
    let name = trimmed.rsplit(['\\', '/']).next()?.trim();
    if name.is_empty() || name == "?" || name == "." || name == ".." {
        return None;
    }
    Some(name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::project_name;

    #[test]
    fn derives_the_last_folder_for_windows_unc_and_posix_paths() {
        let cases = [
            (r"C:\Users\dev\projects\klauvie", Some("klauvie")),
            (r"C:\Users\dev\projects\klauvie\", Some("klauvie")),
            (r"C:\Users\dev\projects\klauvie\\\", Some("klauvie")),
            ("C:/Users/dev/projects/klauvie", Some("klauvie")),
            (r"C:\Users\dev/mixed\name/", Some("name")),
            (r"C:\", Some("C:")),
            ("C:", Some("C:")),
            (r"\\server\share\team\repo", Some("repo")),
            (r"\\server\share\", Some("share")),
            (r"\\?\C:\work\repo", Some("repo")),
            (r"\\?\", None),
            ("/home/dev/repo", Some("repo")),
            ("/home/dev/repo/", Some("repo")),
            ("/", None),
            (r"\\", None),
            ("relative", Some("relative")),
            (r"C:\work\..", None),
            (r"C:\work\.", None),
            (r"C:\Users\dev\Masaüstü\Proje Adı", Some("Proje Adı")),
        ];
        for (input, expected) in cases {
            assert_eq!(project_name(input).as_deref(), expected, "{input}");
        }
    }
}
