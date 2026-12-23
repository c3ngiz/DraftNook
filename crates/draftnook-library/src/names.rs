use std::path::{Path, PathBuf};

/// A path in the folder that is not taken: `Bank.dnk`, `Bank 2.dnk` and so on.
pub fn free_path(folder: &Path, name: &str) -> PathBuf {
    let (stem, ending) = match name.rsplit_once('.') {
        Some((stem, ending)) if ending.eq_ignore_ascii_case("dnk") => (stem, ".dnk"),
        _ => (name, ""),
    };
    let numbered = (2..).map(|number| format!("{stem} {number}{ending}"));
    let mut names = [name.to_owned()].into_iter().chain(numbered);
    // Without an answer, the path counts as taken, so nothing is ever overwritten.
    let is_free = |path: &PathBuf| path.try_exists().is_ok_and(|exists| !exists);
    let path = names
        .by_ref()
        .take(10_000)
        .map(|name| folder.join(name))
        .find(is_free);
    path.unwrap_or_else(|| folder.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    #[test]
    fn taken_names_get_a_number() {
        let folder = Folder::new("names");
        let next = |name| {
            let path = free_path(&folder.path, name);
            path.file_name().unwrap().to_string_lossy().into_owned()
        };
        assert_eq!(next("App.dnk"), "App.dnk");
        folder.write("App.dnk");
        assert_eq!(next("app.dnk"), "app 2.dnk");
        folder.write("App 2.dnk");
        assert_eq!(next("App.dnk"), "App 3.dnk");
        folder.write("v1.2/x");
        assert_eq!(next("v1.2"), "v1.2 2");
    }
}
