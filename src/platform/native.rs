use std::fs;
use std::path::{Path, PathBuf};
use sysinfo::System;

pub fn home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// Lists a folder as (name, is_directory), in no particular order.
pub fn list_dir(path: &Path) -> Result<Vec<(String, bool)>, String> {
    let entries = fs::read_dir(path).map_err(|e| e.to_string())?;
    Ok(entries
        .flatten()
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            // Follows symlinks, so linked folders can be entered too.
            (name, entry.path().is_dir())
        })
        .collect())
}

/// Reads a regular file of at most `max` bytes.
pub fn read_file(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("not a regular file".to_owned());
    }
    if meta.len() > max {
        return Err(format!("file is larger than {} MB", max / 1_048_576));
    }
    fs::read(path).map_err(|e| e.to_string())
}

pub fn write_file(path: &Path, text: &str) -> Result<(), String> {
    fs::write(path, text).map_err(|e| e.to_string())
}

pub fn exists(path: &Path) -> bool {
    path.exists()
}

pub fn is_dir(path: &Path) -> bool {
    path.is_dir()
}

pub struct Stats {
    sys: System,
}

impl Stats {
    pub fn new() -> Self {
        Self {
            sys: System::new_all(),
        }
    }

    pub fn refresh(&mut self) {
        self.sys.refresh_cpu();
        self.sys.refresh_memory();
        self.sys.refresh_processes();
    }

    /// Overall CPU use from 0.0 to 1.0.
    pub fn cpu(&self) -> f32 {
        self.sys.global_cpu_info().cpu_usage() / 100.0
    }

    pub fn used_memory(&self) -> u64 {
        self.sys.used_memory()
    }

    pub fn total_memory(&self) -> u64 {
        self.sys.total_memory()
    }

    /// Process names and memory use in bytes. Linux also reports every thread
    /// as an entry with its parent's memory use, so those are left out.
    pub fn processes(&self) -> Vec<(String, u64)> {
        self.sys
            .processes()
            .values()
            .filter(|p| p.thread_kind().is_none())
            .map(|p| (p.name().to_owned(), p.memory()))
            .collect()
    }
}
