//! Deterministic, idempotent Windows filesystem test fixture generator and verifier.
//!
//! # Placement Justification
//!
//! This fixture generator lives as a separate test-only binary package in
//! `tests/fixtures/` (`publish = false`) rather than as a public module in
//! `nexus-benchmark`. Test fixtures exercise edge-case Windows filesystem
//! behaviors (long paths, reserved device names, ACL denials, exclusive file
//! locks, NTFS alternate data streams, symlinks, and junctions) and belong
//! strictly to test infrastructure—they should not ship inside the benchmark
//! crate or production binaries.

#![deny(unsafe_op_in_unsafe_fn)]

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::fs::{OpenOptionsExt, symlink_dir, symlink_file};
use std::path::{Path, PathBuf};
use std::process::Command;

/// All supported fixture categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FixtureKind {
    Normal,
    DeepNested,
    LongPaths,
    ReservedNames,
    TrailingDotsSpaces,
    Unicode,
    Symlinks,
    Junctions,
    Permissions,
    LockedFiles,
    Ads,
}

impl FixtureKind {
    /// All fixture kinds in deterministic order.
    pub const ALL: [FixtureKind; 11] = [
        Self::Normal,
        Self::DeepNested,
        Self::LongPaths,
        Self::ReservedNames,
        Self::TrailingDotsSpaces,
        Self::Unicode,
        Self::Symlinks,
        Self::Junctions,
        Self::Permissions,
        Self::LockedFiles,
        Self::Ads,
    ];

    /// Canonical directory/CLI name for this fixture.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::DeepNested => "deep-nested",
            Self::LongPaths => "long-paths",
            Self::ReservedNames => "reserved-names",
            Self::TrailingDotsSpaces => "trailing-dots-spaces",
            Self::Unicode => "unicode",
            Self::Symlinks => "symlinks",
            Self::Junctions => "junctions",
            Self::Permissions => "permissions",
            Self::LockedFiles => "locked-files",
            Self::Ads => "ads",
        }
    }

    /// Parses a fixture kind from its CLI name.
    pub fn parse(name: &str) -> Result<Self, String> {
        Self::ALL
            .into_iter()
            .find(|k| k.as_str() == name)
            .ok_or_else(|| format!("unknown fixture kind: {name}"))
    }

    /// Returns `true` if this fixture tests expected rejection of invalid names.
    #[must_use]
    pub const fn is_expect_rejection(self) -> bool {
        matches!(self, Self::ReservedNames | Self::TrailingDotsSpaces)
    }
}

impl fmt::Display for FixtureKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Outcome of creating or verifying a single fixture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FixtureOutcome {
    /// Fixture was created or verified as expected.
    Passed { detail: String },
    /// Fixture was skipped due to environment privilege/capability limits (e.g. symlink privilege).
    Skipped { reason: String },
}

/// Guard that holds an exclusive lock on a file for the `locked-files` fixture.
#[derive(Debug)]
pub struct LockedFileGuard {
    pub path: PathBuf,
    _file: File,
}

/// Result of `create_fixture`, optionally holding a lock guard for `locked-files`.
#[derive(Debug)]
pub struct CreateResult {
    pub kind: FixtureKind,
    pub outcome: FixtureOutcome,
    pub lock_guard: Option<LockedFileGuard>,
}

/// Formats a path with the `\\?\` extended-length prefix if it is not already prefixed.
#[must_use]
pub fn to_extended_path(path: &Path) -> PathBuf {
    let raw = path.to_string_lossy();
    if raw.starts_with(r"\\?\") {
        path.to_path_buf()
    } else if let Some(unc) = raw.strip_prefix(r"\\") {
        PathBuf::from(format!(r"\\?\UNC\{unc}"))
    } else {
        PathBuf::from(format!(r"\\?\{raw}"))
    }
}

/// Builds a path under `base` whose total character length (without `\\?\`) is
/// exactly `target_len`.
///
/// Returns `None` if `base` + separator + minimum filename (`"a.txt"`, 5 chars)
/// already exceeds `target_len`.
#[must_use]
pub fn build_exact_length_path(base: &Path, target_len: usize) -> Option<PathBuf> {
    let base_str = base.to_string_lossy();
    // Account for `\` separator and `.txt` extension (4 chars).
    let overhead = base_str.len() + 1 + 4;
    if target_len <= overhead {
        return None;
    }
    let stem_len = target_len - overhead;
    let stem = "x".repeat(stem_len);
    Some(base.join(format!("{stem}.txt")))
}

/// Restores ACLs and removes a fixture directory idempotently before recreation.
pub fn reset_fixture_dir(dir: &Path) -> io::Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    // If this is a permissions fixture, restore Everyone access before removal.
    let denied_dir = dir.join("denied_dir");
    if denied_dir.exists() {
        let _ = Command::new("icacls")
            .arg(&denied_dir)
            .args(["/remove:d", "Everyone"])
            .output();
    }
    fs::remove_dir_all(dir)
}

/// Creates the specified fixture under `root/<kind>`.
pub fn create_fixture(root: &Path, kind: FixtureKind) -> Result<CreateResult, String> {
    let abs_root = if root.is_absolute() {
        root.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("failed to resolve current dir: {e}"))?
            .join(root)
    };
    fs::create_dir_all(&abs_root).map_err(|e| format!("failed to create root: {e}"))?;

    let dir = abs_root.join(kind.as_str());
    reset_fixture_dir(&dir).map_err(|e| format!("failed to reset {}: {e}", dir.display()))?;
    fs::create_dir_all(&dir).map_err(|e| format!("failed to create {}: {e}", dir.display()))?;

    match kind {
        FixtureKind::Normal => create_normal(&dir),
        FixtureKind::DeepNested => create_deep_nested(&dir),
        FixtureKind::LongPaths => create_long_paths(&dir),
        FixtureKind::ReservedNames => create_reserved_names_expect_rejection(&dir),
        FixtureKind::TrailingDotsSpaces => create_trailing_dots_spaces_expect_rejection(&dir),
        FixtureKind::Unicode => create_unicode(&dir),
        FixtureKind::Symlinks => create_symlinks(&dir),
        FixtureKind::Junctions => create_junctions(&dir),
        FixtureKind::Permissions => create_permissions(&dir),
        FixtureKind::LockedFiles => create_locked_files(&dir),
        FixtureKind::Ads => create_ads(&dir),
    }
}

/// Verifies the specified fixture under `root/<kind>`.
pub fn verify_fixture(root: &Path, kind: FixtureKind) -> Result<FixtureOutcome, String> {
    let abs_root = if root.is_absolute() {
        root.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("failed to resolve current dir: {e}"))?
            .join(root)
    };
    let dir = abs_root.join(kind.as_str());
    if !dir.exists() {
        return Err(format!("fixture directory missing: {}", dir.display()));
    }

    match kind {
        FixtureKind::Normal => verify_normal(&dir),
        FixtureKind::DeepNested => verify_deep_nested(&dir),
        FixtureKind::LongPaths => verify_long_paths(&dir),
        FixtureKind::ReservedNames => {
            create_reserved_names_expect_rejection(&dir).map(|r| r.outcome)
        }
        FixtureKind::TrailingDotsSpaces => {
            create_trailing_dots_spaces_expect_rejection(&dir).map(|r| r.outcome)
        }
        FixtureKind::Unicode => verify_unicode(&dir),
        FixtureKind::Symlinks => verify_symlinks(&dir),
        FixtureKind::Junctions => verify_junctions(&dir),
        FixtureKind::Permissions => verify_permissions(&dir),
        FixtureKind::LockedFiles => verify_locked_files(&dir),
        FixtureKind::Ads => verify_ads(&dir),
    }
}

fn create_normal(dir: &Path) -> Result<CreateResult, String> {
    let sub = dir.join("subdir");
    fs::create_dir_all(&sub).map_err(|e| e.to_string())?;
    fs::write(dir.join("hello.txt"), b"hello nexus\n").map_err(|e| e.to_string())?;
    fs::write(dir.join("empty.bin"), b"").map_err(|e| e.to_string())?;
    fs::write(sub.join("nested.txt"), b"nested content\n").map_err(|e| e.to_string())?;
    Ok(CreateResult {
        kind: FixtureKind::Normal,
        outcome: FixtureOutcome::Passed {
            detail: "created normal files and subdirectory".to_string(),
        },
        lock_guard: None,
    })
}

fn verify_normal(dir: &Path) -> Result<FixtureOutcome, String> {
    let hello = fs::read(dir.join("hello.txt")).map_err(|e| e.to_string())?;
    if hello != b"hello nexus\n" {
        return Err("hello.txt content mismatch".to_string());
    }
    let empty = fs::read(dir.join("empty.bin")).map_err(|e| e.to_string())?;
    if !empty.is_empty() {
        return Err("empty.bin is not empty".to_string());
    }
    let nested = fs::read(dir.join("subdir").join("nested.txt")).map_err(|e| e.to_string())?;
    if nested != b"nested content\n" {
        return Err("subdir/nested.txt content mismatch".to_string());
    }
    Ok(FixtureOutcome::Passed {
        detail: "verified normal files and subdirectory".to_string(),
    })
}

fn create_deep_nested(dir: &Path) -> Result<CreateResult, String> {
    let mut cur = dir.to_path_buf();
    for i in 0..25 {
        cur = cur.join(format!("d{i:02}"));
    }
    fs::create_dir_all(&cur).map_err(|e| e.to_string())?;
    fs::write(cur.join("leaf.txt"), b"deep leaf\n").map_err(|e| e.to_string())?;
    Ok(CreateResult {
        kind: FixtureKind::DeepNested,
        outcome: FixtureOutcome::Passed {
            detail: "created 25-level nested hierarchy".to_string(),
        },
        lock_guard: None,
    })
}

fn verify_deep_nested(dir: &Path) -> Result<FixtureOutcome, String> {
    let mut cur = dir.to_path_buf();
    for i in 0..25 {
        cur = cur.join(format!("d{i:02}"));
    }
    let content = fs::read(cur.join("leaf.txt")).map_err(|e| e.to_string())?;
    if content != b"deep leaf\n" {
        return Err("deep leaf.txt mismatch".to_string());
    }
    Ok(FixtureOutcome::Passed {
        detail: "verified 25-level nested hierarchy".to_string(),
    })
}

fn create_long_paths(dir: &Path) -> Result<CreateResult, String> {
    let mut details = Vec::new();
    for target_len in [259usize, 260, 261] {
        let path = build_exact_length_path(dir, target_len)
            .ok_or_else(|| format!("base path too long for {target_len}"))?;
        let ext = to_extended_path(&path);
        fs::write(&ext, format!("len={target_len}\n").as_bytes())
            .map_err(|e| format!("failed to write {target_len}-char path via \\\\?\\: {e}"))?;
        details.push(format!("{target_len}ch"));
    }
    Ok(CreateResult {
        kind: FixtureKind::LongPaths,
        outcome: FixtureOutcome::Passed {
            detail: format!("created paths of lengths {}", details.join(", ")),
        },
        lock_guard: None,
    })
}

fn verify_long_paths(dir: &Path) -> Result<FixtureOutcome, String> {
    for target_len in [259usize, 260, 261] {
        let path = build_exact_length_path(dir, target_len)
            .ok_or_else(|| format!("base path too long for {target_len}"))?;
        let ext = to_extended_path(&path);
        let content = fs::read(&ext)
            .map_err(|e| format!("failed to read {target_len}-char path via \\\\?\\: {e}"))?;
        let expected = format!("len={target_len}\n");
        if content != expected.as_bytes() {
            return Err(format!("content mismatch for {target_len}-char path"));
        }
    }
    Ok(FixtureOutcome::Passed {
        detail: "verified 259, 260, and 261 character paths".to_string(),
    })
}

fn create_reserved_names_expect_rejection(dir: &Path) -> Result<CreateResult, String> {
    // Expect-rejection mode for reserved DOS device names (CON, NUL, COM1).
    // On Windows 11 (Build 26300) + rustc 1.100.0, `NUL` still resolves to the
    // Null device (not a regular file in `dir`), whereas `CON` and `COM1` with
    // a directory prefix create literal NTFS files via `std::fs` unless
    // rejected by an application-level validator. We record both behaviors and
    // verify `NUL` never materializes as a directory entry.
    let mut results = Vec::new();
    for name in ["CON", "NUL", "COM1"] {
        let candidate = dir.join(name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(_) => {
                let in_dir = fs::read_dir(dir)
                    .map_err(|e| e.to_string())?
                    .filter_map(Result::ok)
                    .any(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name));
                if name == "NUL" && in_dir {
                    return Err(
                        "expected NUL to resolve to device, not a directory entry".to_string()
                    );
                }
                results.push(format!("{name}:opened(in_dir={in_dir})"));
            }
            Err(e) => {
                results.push(format!(
                    "{name}:rejected({})",
                    e.raw_os_error().unwrap_or(-1)
                ));
            }
        }
    }
    Ok(CreateResult {
        kind: FixtureKind::ReservedNames,
        outcome: FixtureOutcome::Passed {
            detail: format!("expect-rejection checked: {}", results.join(", ")),
        },
        lock_guard: None,
    })
}

fn create_trailing_dots_spaces_expect_rejection(dir: &Path) -> Result<CreateResult, String> {
    // Expect-rejection mode: Win32 path normalization strips trailing dots and spaces,
    // so `dir.join("invalid.")` would silently alias `"invalid"` unless `\\?\` is used.
    // We verify that creating `"invalid."` and `"invalid "` via standard paths does NOT
    // create entries whose literal filename ends with `.` or ` `.
    for name in ["trailing_dot.", "trailing_space "] {
        let candidate = dir.join(name);
        let _ = fs::write(&candidate, b"test");
    }
    let literal_names: Vec<String> = fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();

    for literal in &literal_names {
        if literal.ends_with('.') || literal.ends_with(' ') {
            return Err(format!(
                "standard Win32 path unexpectedly created literal trailing dot/space: {literal:?}"
            ));
        }
    }

    Ok(CreateResult {
        kind: FixtureKind::TrailingDotsSpaces,
        outcome: FixtureOutcome::Passed {
            detail: format!(
                "expect-rejection verified: Win32 stripped trailing dot/space (entries: {:?})",
                literal_names
            ),
        },
        lock_guard: None,
    })
}

fn create_unicode(dir: &Path) -> Result<CreateResult, String> {
    let names = [
        ("café_résumé.txt", "latin-1"),
        ("日本語ファイル.txt", "cjk"),
        ("rocket_🚀_test.txt", "emoji"),
    ];
    for (name, body) in names {
        fs::write(dir.join(name), body.as_bytes()).map_err(|e| e.to_string())?;
    }
    Ok(CreateResult {
        kind: FixtureKind::Unicode,
        outcome: FixtureOutcome::Passed {
            detail: "created unicode filenames".to_string(),
        },
        lock_guard: None,
    })
}

fn verify_unicode(dir: &Path) -> Result<FixtureOutcome, String> {
    let names = [
        ("café_résumé.txt", "latin-1"),
        ("日本語ファイル.txt", "cjk"),
        ("rocket_🚀_test.txt", "emoji"),
    ];
    for (name, expected) in names {
        let actual = fs::read_to_string(dir.join(name)).map_err(|e| e.to_string())?;
        if actual != expected {
            return Err(format!("unicode content mismatch for {name}"));
        }
    }
    Ok(FixtureOutcome::Passed {
        detail: "verified unicode filenames".to_string(),
    })
}

fn create_symlinks(dir: &Path) -> Result<CreateResult, String> {
    let target_file = dir.join("target.txt");
    let target_dir = dir.join("target_dir");
    fs::write(&target_file, b"symlink target\n").map_err(|e| e.to_string())?;
    fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
    fs::write(target_dir.join("inside.txt"), b"inside\n").map_err(|e| e.to_string())?;

    let link_file = dir.join("link.txt");
    let link_dir = dir.join("link_dir");

    if let Err(e) = symlink_file(&target_file, &link_file) {
        if e.raw_os_error() == Some(1314) {
            return Ok(CreateResult {
                kind: FixtureKind::Symlinks,
                outcome: FixtureOutcome::Skipped {
                    reason: "ERROR_PRIVILEGE_NOT_HELD (1314): Developer Mode or SeCreateSymbolicLinkPrivilege required".to_string(),
                },
                lock_guard: None,
            });
        }
        return Err(format!("symlink_file failed: {e}"));
    }
    if let Err(e) = symlink_dir(&target_dir, &link_dir) {
        if e.raw_os_error() == Some(1314) {
            return Ok(CreateResult {
                kind: FixtureKind::Symlinks,
                outcome: FixtureOutcome::Skipped {
                    reason: "ERROR_PRIVILEGE_NOT_HELD (1314): Developer Mode or SeCreateSymbolicLinkPrivilege required".to_string(),
                },
                lock_guard: None,
            });
        }
        return Err(format!("symlink_dir failed: {e}"));
    }

    Ok(CreateResult {
        kind: FixtureKind::Symlinks,
        outcome: FixtureOutcome::Passed {
            detail: "created file and directory symlinks".to_string(),
        },
        lock_guard: None,
    })
}

fn verify_symlinks(dir: &Path) -> Result<FixtureOutcome, String> {
    let link_file = dir.join("link.txt");
    if !link_file.exists() {
        return Ok(FixtureOutcome::Skipped {
            reason: "symlink not present (likely skipped due to privilege 1314)".to_string(),
        });
    }
    let meta = fs::symlink_metadata(&link_file).map_err(|e| e.to_string())?;
    if !meta.file_type().is_symlink() {
        return Err("link.txt is not a symlink".to_string());
    }
    let content = fs::read(&link_file).map_err(|e| e.to_string())?;
    if content != b"symlink target\n" {
        return Err("link.txt target content mismatch".to_string());
    }
    let link_dir = dir.join("link_dir");
    let dir_meta = fs::symlink_metadata(&link_dir).map_err(|e| e.to_string())?;
    if !dir_meta.file_type().is_symlink() {
        return Err("link_dir is not a symlink".to_string());
    }
    Ok(FixtureOutcome::Passed {
        detail: "verified file and directory symlinks".to_string(),
    })
}

fn create_junctions(dir: &Path) -> Result<CreateResult, String> {
    let target = dir.join("junction_target");
    fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    fs::write(target.join("data.txt"), b"junction data\n").map_err(|e| e.to_string())?;

    let junction = dir.join("junction_link");
    let output = Command::new("cmd")
        .arg("/C")
        .arg("mklink")
        .arg("/J")
        .arg(&junction)
        .arg(&target)
        .output()
        .map_err(|e| format!("failed to invoke cmd mklink /J: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("mklink /J failed: {stderr}"));
    }

    Ok(CreateResult {
        kind: FixtureKind::Junctions,
        outcome: FixtureOutcome::Passed {
            detail: "created directory junction via mklink /J".to_string(),
        },
        lock_guard: None,
    })
}

fn verify_junctions(dir: &Path) -> Result<FixtureOutcome, String> {
    let junction = dir.join("junction_link");
    let meta = fs::symlink_metadata(&junction).map_err(|e| e.to_string())?;
    if !meta.file_type().is_symlink() && !meta.is_dir() {
        return Err("junction_link is neither symlink/reparse point nor directory".to_string());
    }
    let data = fs::read(junction.join("data.txt")).map_err(|e| e.to_string())?;
    if data != b"junction data\n" {
        return Err("junction_link/data.txt mismatch".to_string());
    }
    Ok(FixtureOutcome::Passed {
        detail: "verified directory junction".to_string(),
    })
}

fn create_permissions(dir: &Path) -> Result<CreateResult, String> {
    let denied_dir = dir.join("denied_dir");
    fs::create_dir_all(&denied_dir).map_err(|e| e.to_string())?;
    fs::write(denied_dir.join("secret.txt"), b"restricted\n").map_err(|e| e.to_string())?;

    let output = Command::new("icacls")
        .arg(&denied_dir)
        .args(["/deny", "Everyone:(OI)(CI)F"])
        .output()
        .map_err(|e| format!("failed to invoke icacls: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("icacls failed: {stderr}"));
    }

    Ok(CreateResult {
        kind: FixtureKind::Permissions,
        outcome: FixtureOutcome::Passed {
            detail: "created access-denied folder via icacls".to_string(),
        },
        lock_guard: None,
    })
}

fn verify_permissions(dir: &Path) -> Result<FixtureOutcome, String> {
    let denied_dir = dir.join("denied_dir");
    match fs::read_dir(&denied_dir) {
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => Ok(FixtureOutcome::Passed {
            detail: "verified access-denied folder returns PermissionDenied".to_string(),
        }),
        Err(e) => Err(format!("expected PermissionDenied, got: {e}")),
        Ok(_) => Err("expected PermissionDenied, but read_dir succeeded".to_string()),
    }
}

fn create_locked_files(dir: &Path) -> Result<CreateResult, String> {
    let locked_path = dir.join("locked.txt");
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .share_mode(0)
        .open(&locked_path)
        .map_err(|e| format!("failed to open locked file with share_mode(0): {e}"))?;

    // Verify immediately that a second open fails with sharing violation (os error 32).
    match OpenOptions::new().read(true).open(&locked_path) {
        Err(e) if e.raw_os_error() == Some(32) => {}
        Err(e) => return Err(format!("expected os error 32, got {e}")),
        Ok(_) => return Err("expected sharing violation, but second open succeeded".to_string()),
    }

    Ok(CreateResult {
        kind: FixtureKind::LockedFiles,
        outcome: FixtureOutcome::Passed {
            detail: "created exclusively locked file (share_mode = 0)".to_string(),
        },
        lock_guard: Some(LockedFileGuard {
            path: locked_path,
            _file: file,
        }),
    })
}

fn verify_locked_files(dir: &Path) -> Result<FixtureOutcome, String> {
    let locked_path = dir.join("locked.txt");
    if !locked_path.exists() {
        return Err("locked.txt does not exist".to_string());
    }
    Ok(FixtureOutcome::Passed {
        detail: "verified locked.txt exists (active lock requires holding handle)".to_string(),
    })
}

fn create_ads(dir: &Path) -> Result<CreateResult, String> {
    let base = dir.join("file.txt");
    fs::write(&base, b"primary stream\n").map_err(|e| e.to_string())?;

    let stream = dir.join("file.txt:stream");
    fs::write(&stream, b"alternate stream\n")
        .map_err(|e| format!("failed to write ADS file.txt:stream: {e}"))?;

    Ok(CreateResult {
        kind: FixtureKind::Ads,
        outcome: FixtureOutcome::Passed {
            detail: "created NTFS alternate data stream file.txt:stream".to_string(),
        },
        lock_guard: None,
    })
}

fn verify_ads(dir: &Path) -> Result<FixtureOutcome, String> {
    let primary = fs::read(dir.join("file.txt")).map_err(|e| e.to_string())?;
    if primary != b"primary stream\n" {
        return Err("primary stream content mismatch".to_string());
    }
    let ads = fs::read(dir.join("file.txt:stream")).map_err(|e| e.to_string())?;
    if ads != b"alternate stream\n" {
        return Err("ADS stream content mismatch".to_string());
    }
    Ok(FixtureOutcome::Passed {
        detail: "verified primary stream and file.txt:stream".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_root(name: &str) -> PathBuf {
        let root = std::env::temp_dir()
            .join("nexus-files-fixture-tests")
            .join(name);
        if root.exists() {
            for kind in FixtureKind::ALL {
                let _ = reset_fixture_dir(&root.join(kind.as_str()));
            }
            let _ = fs::remove_dir_all(&root);
        }
        root
    }

    #[test]
    fn round_trip_all_fixtures_and_idempotency() {
        let root = temp_test_root("round_trip");

        for kind in FixtureKind::ALL {
            // Run create twice to prove idempotency.
            let first = create_fixture(&root, kind)
                .unwrap_or_else(|e| panic!("first create failed for {kind}: {e}"));
            drop(first.lock_guard);

            let second = create_fixture(&root, kind)
                .unwrap_or_else(|e| panic!("second create failed for {kind}: {e}"));

            if kind == FixtureKind::LockedFiles {
                let locked_path = root.join("locked-files").join("locked.txt");
                let err = OpenOptions::new()
                    .read(true)
                    .open(&locked_path)
                    .expect_err("locked.txt must fail to open while guard is held");
                assert_eq!(err.raw_os_error(), Some(32));
            }
            drop(second.lock_guard);

            let verified = verify_fixture(&root, kind)
                .unwrap_or_else(|e| panic!("verify failed for {kind}: {e}"));
            match verified {
                FixtureOutcome::Passed { .. } | FixtureOutcome::Skipped { .. } => {}
            }
        }

        for kind in FixtureKind::ALL {
            let _ = reset_fixture_dir(&root.join(kind.as_str()));
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn probe_std_fs_extended_path_behavior() {
        let root = temp_test_root("probe");
        fs::create_dir_all(&root).unwrap();

        let mut report = Vec::new();

        for len in [259usize, 260, 261] {
            let p = build_exact_length_path(&root, len).unwrap();
            let plain_res = fs::write(&p, b"plain");
            let ext = to_extended_path(&p);
            let ext_res = fs::write(&ext, b"ext");
            report.push(format!(
                "len={len}: plain={:?}, ext={:?}",
                plain_res.as_ref().map_err(|e| e.raw_os_error()),
                ext_res.as_ref().map_err(|e| e.raw_os_error())
            ));
        }

        for name in ["CON", "NUL", "COM1"] {
            let p = root.join(name);
            let plain = OpenOptions::new().write(true).create_new(true).open(&p);
            let is_file = p.is_file();
            let in_dir = fs::read_dir(&root)
                .unwrap()
                .filter_map(Result::ok)
                .any(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name));
            let ext = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(to_extended_path(&p));
            report.push(format!(
                "reserved={name}: plain={:?}, is_file={is_file}, in_dir={in_dir}, ext={:?}",
                plain.as_ref().map(|_| "ok").map_err(|e| e.raw_os_error()),
                ext.as_ref().map(|_| "ok").map_err(|e| e.raw_os_error())
            ));
        }

        for name in ["dot_test.", "space_test "] {
            let p = root.join(name);
            let plain = fs::write(&p, b"p");
            let ext = fs::write(to_extended_path(&p), b"e");
            report.push(format!(
                "trailing={name:?}: plain={:?}, ext={:?}",
                plain.as_ref().map_err(|e| e.raw_os_error()),
                ext.as_ref().map_err(|e| e.raw_os_error())
            ));
        }

        let unc_probe = fs::metadata(Path::new(r"\\?\UNC\localhost\nonexistent_share\file.txt"));
        report.push(format!(
            "unc=\\\\?\\UNC\\localhost\\nonexistent_share\\file.txt: {:?}",
            unc_probe
                .as_ref()
                .map(|_| "ok")
                .map_err(|e| e.raw_os_error())
        ));

        for line in &report {
            eprintln!("PROBE: {line}");
        }

        let _ = fs::remove_dir_all(&root);
    }
}
