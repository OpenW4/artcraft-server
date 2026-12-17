use crate::catalog::Release;
use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
};

fn add_directory(paths: &mut BTreeSet<PathBuf>, directory: &Path, release: &Release) {
    for filename in [release.cli(), release.gui()] {
        let candidate = directory.join(filename);
        if candidate.is_file() {
            paths.insert(candidate);
        }
    }
}

pub fn detect(release: &Release) -> Vec<PathBuf> {
    let mut paths = BTreeSet::new();
    if let Some(path) = env::var_os("PATH") {
        for directory in env::split_paths(&path).filter(|path| path.is_absolute()) {
            add_directory(&mut paths, &directory, release);
        }
    }
    let roots = [
        ("ProgramFiles", "ArtCraft"),
        ("ProgramFiles(x86)", "ArtCraft"),
        ("LOCALAPPDATA", r"Programs\ArtCraft"),
        ("LOCALAPPDATA", "Programs"),
        ("ProgramFiles", ""),
    ];
    for (variable, suffix) in roots {
        let Some(base) = env::var_os(variable) else {
            continue;
        };
        let root = PathBuf::from(base).join(suffix);
        if suffix.ends_with("ArtCraft") {
            add_directory(&mut paths, &root, release);
        }
        if let Ok(entries) = fs::read_dir(root) {
            for entry in entries.flatten() {
                if entry.file_name().eq_ignore_ascii_case(&release.app) {
                    add_directory(&mut paths, &entry.path(), release);
                }
            }
        }
    }
    paths.into_iter().collect()
}
