// On the desktop this module is only used by tests, which don't call all of it.
#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const HOME: &str = "/home/guest";

const WELCOME: &str = "Welcome to Oxide Desktop!

This is the browser demo. Things to try:

- Drag a window by its title bar to a screen edge or corner to snap it
- Open Settings and change the wallpaper and accent colour
- Open Start, type \"calc\" and press Enter
- Edit this file and press Ctrl+S

Files here live in memory and are forgotten when you reload the page.
The desktop version works with your real files.

Source code: https://github.com/bhaktaravin/Oxide-Desktop
";

/// `None` is a folder, `Some` is a file's contents.
type Files = BTreeMap<PathBuf, Option<Vec<u8>>>;

thread_local! {
    static FILES: RefCell<Files> = RefCell::new(starting_files());
}

fn starting_files() -> Files {
    let mut files = Files::new();
    for dir in ["", "Documents", "Music", "Pictures", "Projects"] {
        files.insert(Path::new(HOME).join(dir), None);
    }
    files.insert(PathBuf::from("/home"), None);
    files.insert(PathBuf::from("/"), None);
    let contents: [(&str, &[u8]); 6] = [
        ("welcome.txt", WELCOME.as_bytes()),
        (
            "Documents/ideas.md",
            b"# Ideas\n\n- Window animations\n- A terminal app\n- More wallpapers\n",
        ),
        (
            "Documents/shopping.txt",
            b"Milk\nBread\nCoffee\nMore coffee\n",
        ),
        (
            "Projects/hello.rs",
            b"fn main() {\n    println!(\"Hello from Oxide Desktop!\");\n}\n",
        ),
        // Placeholders that show off the icons; Notepad refuses to open them.
        ("Pictures/sunset.png", b"\x89PNG\0"),
        ("Music/demo.mp3", b"ID3\0"),
    ];
    for (name, data) in contents {
        files.insert(Path::new(HOME).join(name), Some(data.to_vec()));
    }
    files
}

pub fn home_dir() -> PathBuf {
    PathBuf::from(HOME)
}

/// Lists a folder as (name, is_directory), in no particular order.
pub fn list_dir(path: &Path) -> Result<Vec<(String, bool)>, String> {
    if !is_dir(path) {
        return Err("folder not found".to_owned());
    }
    FILES.with_borrow(|files| {
        Ok(files
            .iter()
            .filter(|(p, _)| p.parent() == Some(path))
            .filter_map(|(p, data)| {
                let name = p.file_name()?.to_string_lossy().into_owned();
                Some((name, data.is_none()))
            })
            .collect())
    })
}

/// Reads a file of at most `max` bytes.
pub fn read_file(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    FILES.with_borrow(|files| match files.get(path) {
        None => Err("file not found".to_owned()),
        Some(None) => Err("not a regular file".to_owned()),
        Some(Some(data)) if data.len() as u64 > max => {
            Err(format!("file is larger than {} MB", max / 1_048_576))
        }
        Some(Some(data)) => Ok(data.clone()),
    })
}

pub fn write_file(path: &Path, text: &str) -> Result<(), String> {
    if is_dir(path) {
        return Err("is a folder".to_owned());
    }
    if !path.parent().is_some_and(is_dir) {
        return Err("folder not found".to_owned());
    }
    FILES.with_borrow_mut(|files| files.insert(path.to_owned(), Some(text.into())));
    Ok(())
}

pub fn exists(path: &Path) -> bool {
    FILES.with_borrow(|files| files.contains_key(path))
}

pub fn is_dir(path: &Path) -> bool {
    FILES.with_borrow(|files| matches!(files.get(path), Some(None)))
}

/// Made-up numbers that move like real ones. The UI says they are simulated.
pub struct Stats {
    tick: u32,
}

const MB: u64 = 1_048_576;

impl Stats {
    pub fn new() -> Self {
        Self { tick: 0 }
    }

    pub fn refresh(&mut self) {
        self.tick = self.tick.wrapping_add(1);
    }

    /// Overall CPU use from 0.0 to 1.0.
    pub fn cpu(&self) -> f32 {
        let t = self.tick as f32;
        let spike = if self.tick % 17 < 2 { 0.25 } else { 0.0 };
        0.22 + 0.09 * (t * 0.45).sin() + 0.05 * (t * 1.9).sin() + spike
    }

    pub fn used_memory(&self) -> u64 {
        let wave = (self.tick as f32 * 0.12).sin();
        (3400.0 + 220.0 * wave) as u64 * MB
    }

    pub fn total_memory(&self) -> u64 {
        8192 * MB
    }

    /// Process names and memory use in bytes.
    pub fn processes(&self) -> Vec<(String, u64)> {
        [
            ("web-browser", 1240),
            ("oxide-desktop", 410),
            ("music-player", 265),
            ("window-manager", 180),
            ("file-indexer", 96),
            ("clock", 24),
        ]
        .iter()
        .enumerate()
        .map(|(i, (name, mb))| {
            let wave = (self.tick as f32 * 0.3 + i as f32).sin();
            let size = *mb as f32 * (1.0 + 0.03 * wave);
            ((*name).to_owned(), (size * MB as f32) as u64)
        })
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_files_can_be_listed_read_and_saved() {
        let home = home_dir();
        let names: Vec<_> = list_dir(&home).unwrap();
        assert!(names.contains(&("Documents".to_owned(), true)));
        assert!(names.contains(&("welcome.txt".to_owned(), false)));

        let path = home.join("Documents/new.txt");
        assert!(!exists(&path));
        write_file(&path, "hi").unwrap();
        assert_eq!(read_file(&path, 10).unwrap(), b"hi");
        assert!(read_file(&path, 1).is_err());
    }

    #[test]
    fn demo_files_reject_bad_paths() {
        let home = home_dir();
        assert!(write_file(&home, "x").is_err());
        assert!(write_file(&home.join("nope/a.txt"), "x").is_err());
        assert!(read_file(&home, 10).is_err());
        assert!(list_dir(&home.join("welcome.txt")).is_err());
        assert_eq!(list_dir(Path::new("/")).unwrap().len(), 1);
    }

    #[test]
    fn simulated_stats_stay_in_range() {
        let mut stats = Stats::new();
        for _ in 0..500 {
            stats.refresh();
            assert!((0.0..=1.0).contains(&stats.cpu()));
            assert!(stats.used_memory() < stats.total_memory());
        }
    }
}
