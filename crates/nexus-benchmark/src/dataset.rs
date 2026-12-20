//! Deterministic benchmark dataset generator and verifier for NEXUS FILES.
//!
//! Generates reproducible directory trees and file contents from a `u64` seed
//! using an inline [`SplitMix64`] PRNG so that R4 (Explorer baseline) and
//! P14 (NEXUS FILES comparison) operate on byte-identical datasets.
//!
//! # Idempotency and Seed Conflict Policy
//!
//! - Running [`create_dataset`] twice on the same `root` with the **same**
//!   dataset name and seed is a no-op once a matching manifest exists.
//! - Running [`create_dataset`] on a `root` whose existing manifest has a
//!   **different** dataset name or seed is refused with an error, preventing
//!   accidental mixing of datasets from different seeds.
//!
//! # Manifest Tamper Detection
//!
//! The manifest records `dataset_name`, `seed`, `file_count`, `total_bytes`,
//! `directory_count`, and `created_unix_secs`. An optional SHA-256 digest of
//! the manifest fields is omitted because no cryptographic hash dependency is
//! included in P0; instead, [`verify_dataset`] re-derives every directory,
//! filename, size, and byte stream directly from `(dataset_name, seed)`.

#![deny(unsafe_op_in_unsafe_fn)]

use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use nexus_core::Error as CoreError;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::core::PCWSTR;

/// Manifest filename written at the root of every generated dataset.
pub const MANIFEST_FILE_NAME: &str = "nexus-dataset-manifest.json";

const IO_CHUNK_BYTES: usize = 64 * 1024;
const SMALL_100K_COUNT: usize = 100_000;
const MIXED_10K_DIRS: usize = 100;
const MIXED_10K_FILES_PER_DIR: usize = 100;
const LARGE_FILES_COUNT: usize = 5;
const LARGE_FILE_BYTES: u64 = 2 * 1024 * 1024 * 1024; // 2 GiB

/// Inline deterministic 64-bit SplitMix64 PRNG.
///
/// Chosen over external crates (`rand`) to keep `nexus-benchmark` dependency-free
/// for PRNGs while guaranteeing identical output across Rust versions and runs.
#[derive(Debug, Clone)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Creates a new PRNG seeded with `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Advances the state and returns the next pseudo-random `u64`.
    #[must_use]
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Returns a deterministic `u64` in `min..=max`.
    #[must_use]
    pub fn gen_range_inclusive(&mut self, min: u64, max: u64) -> u64 {
        if min >= max {
            return min;
        }
        let span = max - min + 1;
        min + (self.next_u64() % span)
    }

    /// Fills `buf` with deterministic pseudo-random bytes.
    pub fn fill_bytes(&mut self, buf: &mut [u8]) {
        let (chunks, rem) = buf.as_chunks_mut::<8>();
        for chunk in chunks {
            *chunk = self.next_u64().to_le_bytes();
        }
        if !rem.is_empty() {
            let tail = self.next_u64().to_le_bytes();
            rem.copy_from_slice(&tail[..rem.len()]);
        }
    }
}

/// Named benchmark dataset presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatasetPreset {
    /// 100,000 files (1–4 KB) in a single flat directory.
    Small100k,
    /// 10,000 files (0 B–10 MB, 90% small / 10% large) across 100 directories × 100 files.
    Mixed10k,
    /// 5 real files of 2 GiB each (10 GiB total) in a single flat directory.
    LargeFiles,
    /// Small 100-file dataset (10 dirs × 10 files) used exclusively by `cargo test`.
    TinyTest,
}

impl DatasetPreset {
    /// Canonical CLI name for this dataset preset.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Small100k => "small_100k",
            Self::Mixed10k => "mixed_10k",
            Self::LargeFiles => "large_files",
            Self::TinyTest => "tiny_test",
        }
    }

    /// Parses a dataset preset from its CLI name (`small_100k`, `mixed_10k`, `large_files`).
    pub fn parse(name: &str) -> Result<Self, DatasetError> {
        match name {
            "small_100k" => Ok(Self::Small100k),
            "mixed_10k" => Ok(Self::Mixed10k),
            "large_files" => Ok(Self::LargeFiles),
            "tiny_test" => Ok(Self::TinyTest),
            _ => Err(DatasetError::InvalidArgument(format!(
                "unknown dataset name '{name}' (expected small_100k, mixed_10k, or large_files)"
            ))),
        }
    }

    /// Minimum required disk space in bytes before generation begins.
    #[must_use]
    pub const fn estimated_required_bytes(self) -> u64 {
        match self {
            Self::Small100k => SMALL_100K_COUNT as u64 * 4096,
            // Conservative upper bound check for mixed_10k (~10% up to 10 MiB = ~5 GiB).
            Self::Mixed10k => 6 * 1024 * 1024 * 1024,
            Self::LargeFiles => LARGE_FILES_COUNT as u64 * LARGE_FILE_BYTES,
            Self::TinyTest => 100 * 4096,
        }
    }
}

/// JSON manifest written to `nexus-dataset-manifest.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "json", derive(serde::Serialize, serde::Deserialize))]
pub struct DatasetManifest {
    pub dataset_name: String,
    pub seed: u64,
    pub file_count: usize,
    pub total_bytes: u64,
    pub directory_count: usize,
    pub created_unix_secs: u64,
}

/// Result of [`create_dataset`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DatasetCreateOutcome {
    Created(DatasetManifest),
    AlreadyExists(DatasetManifest),
}

/// Error returned by dataset generation or verification.
#[derive(Debug)]
pub enum DatasetError {
    Core(CoreError),
    Io(std::io::Error),
    InvalidArgument(String),
    SeedConflict {
        existing_name: String,
        existing_seed: u64,
        requested_name: String,
        requested_seed: u64,
    },
    VerificationFailed(String),
}

impl std::fmt::Display for DatasetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Core(e) => write!(f, "{e}"),
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::InvalidArgument(msg) => f.write_str(msg),
            Self::SeedConflict {
                existing_name,
                existing_seed,
                requested_name,
                requested_seed,
            } => write!(
                f,
                "dataset root already contains '{existing_name}' (seed {existing_seed}), refusing to overwrite with '{requested_name}' (seed {requested_seed})"
            ),
            Self::VerificationFailed(msg) => write!(f, "dataset verification failed: {msg}"),
        }
    }
}

impl std::error::Error for DatasetError {}

impl From<std::io::Error> for DatasetError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<CoreError> for DatasetError {
    fn from(err: CoreError) -> Self {
        Self::Core(err)
    }
}

/// Queries available free bytes on the volume containing `path` using `GetDiskFreeSpaceExW`.
pub fn available_disk_bytes(path: &Path) -> Result<u64, DatasetError> {
    let probe = if path.exists() {
        path.to_path_buf()
    } else {
        path.parent()
            .filter(|p| p.exists())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    };

    let wide: Vec<u16> = probe
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut free_available: u64 = 0;

    // SAFETY:
    // - Why unsafe is necessary: `GetDiskFreeSpaceExW` is a Win32 FFI function.
    // - Preconditions: `wide` is a null-terminated UTF-16 directory path on an existing volume.
    // - Pointer/handle validity: `PCWSTR(wide.as_ptr())` and `&mut free_available` are valid for the call.
    // - Ownership/lifetime assumptions: `GetDiskFreeSpaceExW` writes `free_available` synchronously.
    // - Microsoft Learn: https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getdiskfreespaceexw
    // - Test coverage: `tests::available_disk_bytes_succeeds_for_temp_dir`.
    unsafe { GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut free_available), None, None) }
        .map_err(|e| {
            DatasetError::Core(CoreError::DiskFull {
                path: probe,
                os_error: Some(e.code().0 as u32),
                operation: None,
            })
        })?;

    Ok(free_available)
}

fn check_free_space(root: &Path, required_bytes: u64) -> Result<(), DatasetError> {
    let avail = available_disk_bytes(root)?;
    if avail < required_bytes {
        return Err(DatasetError::Core(CoreError::DiskFull {
            path: root.to_path_buf(),
            os_error: Some(112), // ERROR_DISK_FULL
            operation: None,
        }));
    }
    Ok(())
}

/// Computes the deterministic file size for an entry in `mixed_10k`.
///
/// Distribution: 90% small files (`0..=65_536` bytes, i.e. 0 B–64 KB) and
/// 10% large files (`65_537..=10_485_760` bytes, i.e. 64 KB–10 MB).
/// Justification: mirrors real-world user directories where most files are small
/// documents/configs while a 10% tail of multi-megabyte files exercises
/// sustained sequential I/O without inflating the 10K dataset to ~50 GB.
fn next_mixed_10k_size(rng: &mut SplitMix64) -> u64 {
    let bucket = rng.next_u64() % 10;
    if bucket < 9 {
        rng.gen_range_inclusive(0, 65_536)
    } else {
        rng.gen_range_inclusive(65_537, 10 * 1024 * 1024)
    }
}

struct PlannedSpec {
    directory_count: usize,
    entries: Vec<(PathBuf, u64)>,
    total_bytes: u64,
}

fn plan_dataset(preset: DatasetPreset, seed: u64) -> PlannedSpec {
    let mut size_rng = SplitMix64::new(seed ^ 0xA5A5_5A5A_1234_5678);
    let mut entries = Vec::new();
    let mut total_bytes: u64 = 0;

    let directory_count = match preset {
        DatasetPreset::Small100k => {
            entries.reserve(SMALL_100K_COUNT);
            for i in 0..SMALL_100K_COUNT {
                let size = size_rng.gen_range_inclusive(1024, 4096);
                total_bytes += size;
                entries.push((PathBuf::from(format!("file_{i:06}.bin")), size));
            }
            1
        }
        DatasetPreset::Mixed10k => {
            entries.reserve(MIXED_10K_DIRS * MIXED_10K_FILES_PER_DIR);
            for d in 0..MIXED_10K_DIRS {
                let dir = PathBuf::from(format!("dir_{d:03}"));
                for f in 0..MIXED_10K_FILES_PER_DIR {
                    let size = next_mixed_10k_size(&mut size_rng);
                    total_bytes += size;
                    entries.push((dir.join(format!("file_{f:03}.bin")), size));
                }
            }
            MIXED_10K_DIRS + 1
        }
        DatasetPreset::LargeFiles => {
            entries.reserve(LARGE_FILES_COUNT);
            for i in 0..LARGE_FILES_COUNT {
                total_bytes += LARGE_FILE_BYTES;
                entries.push((PathBuf::from(format!("large_{i:02}.bin")), LARGE_FILE_BYTES));
            }
            1
        }
        DatasetPreset::TinyTest => {
            entries.reserve(100);
            for d in 0..10 {
                let dir = PathBuf::from(format!("dir_{d:02}"));
                for f in 0..10 {
                    let size = size_rng.gen_range_inclusive(64, 1024);
                    total_bytes += size;
                    entries.push((dir.join(format!("file_{f:02}.bin")), size));
                }
            }
            11
        }
    };

    PlannedSpec {
        directory_count,
        entries,
        total_bytes,
    }
}

fn write_deterministic_file(
    path: &Path,
    size: u64,
    content_rng: &mut SplitMix64,
    scratch: &mut [u8],
) -> Result<(), DatasetError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let file = File::create(path)?;
    let mut writer = BufWriter::with_capacity(IO_CHUNK_BYTES, file);
    let mut remaining = size;
    while remaining > 0 {
        let to_write = (remaining.min(scratch.len() as u64)) as usize;
        content_rng.fill_bytes(&mut scratch[..to_write]);
        writer.write_all(&scratch[..to_write])?;
        remaining -= to_write as u64;
    }
    writer.flush()?;
    Ok(())
}

fn verify_deterministic_file(
    path: &Path,
    expected_size: u64,
    content_rng: &mut SplitMix64,
    scratch_expected: &mut [u8],
    scratch_actual: &mut [u8],
) -> Result<(), DatasetError> {
    let meta = fs::metadata(path).map_err(|e| {
        DatasetError::VerificationFailed(format!("missing {}: {e}", path.display()))
    })?;
    if meta.len() != expected_size {
        return Err(DatasetError::VerificationFailed(format!(
            "size mismatch for {}: expected {expected_size}, got {}",
            path.display(),
            meta.len()
        )));
    }
    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(IO_CHUNK_BYTES, file);
    let mut remaining = expected_size;
    while remaining > 0 {
        let to_read = (remaining.min(scratch_expected.len() as u64)) as usize;
        content_rng.fill_bytes(&mut scratch_expected[..to_read]);
        reader
            .read_exact(&mut scratch_actual[..to_read])
            .map_err(|e| {
                DatasetError::VerificationFailed(format!("read failed for {}: {e}", path.display()))
            })?;
        if scratch_expected[..to_read] != scratch_actual[..to_read] {
            return Err(DatasetError::VerificationFailed(format!(
                "content mismatch in {}",
                path.display()
            )));
        }
        remaining -= to_read as u64;
    }
    Ok(())
}

/// Creates a deterministic dataset under `root` and writes its JSON manifest.
pub fn create_dataset(
    root: &Path,
    preset: DatasetPreset,
    seed: u64,
) -> Result<DatasetCreateOutcome, DatasetError> {
    let manifest_path = root.join(MANIFEST_FILE_NAME);
    if manifest_path.exists() {
        let existing = read_manifest(&manifest_path)?;
        if existing.dataset_name == preset.as_str() && existing.seed == seed {
            return Ok(DatasetCreateOutcome::AlreadyExists(existing));
        }
        return Err(DatasetError::SeedConflict {
            existing_name: existing.dataset_name,
            existing_seed: existing.seed,
            requested_name: preset.as_str().to_string(),
            requested_seed: seed,
        });
    }

    fs::create_dir_all(root)?;
    let plan = plan_dataset(preset, seed);
    let required = plan.total_bytes.max(preset.estimated_required_bytes());
    check_free_space(root, required)?;

    let mut content_rng = SplitMix64::new(seed);
    let mut scratch = vec![0u8; IO_CHUNK_BYTES];
    for (rel_path, size) in &plan.entries {
        write_deterministic_file(&root.join(rel_path), *size, &mut content_rng, &mut scratch)?;
    }

    let created_unix_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let manifest = DatasetManifest {
        dataset_name: preset.as_str().to_string(),
        seed,
        file_count: plan.entries.len(),
        total_bytes: plan.total_bytes,
        directory_count: plan.directory_count,
        created_unix_secs,
    };
    write_manifest(&manifest_path, &manifest)?;

    Ok(DatasetCreateOutcome::Created(manifest))
}

/// Verifies an existing dataset under `root` against its manifest and deterministic PRNG stream.
pub fn verify_dataset(root: &Path) -> Result<DatasetManifest, DatasetError> {
    let manifest_path = root.join(MANIFEST_FILE_NAME);
    if !manifest_path.exists() {
        return Err(DatasetError::VerificationFailed(format!(
            "manifest missing at {}",
            manifest_path.display()
        )));
    }
    let manifest = read_manifest(&manifest_path)?;
    let preset = DatasetPreset::parse(&manifest.dataset_name)?;
    let plan = plan_dataset(preset, manifest.seed);

    if manifest.file_count != plan.entries.len()
        || manifest.total_bytes != plan.total_bytes
        || manifest.directory_count != plan.directory_count
    {
        return Err(DatasetError::VerificationFailed(
            "manifest counts do not match dataset specification".to_string(),
        ));
    }

    let mut content_rng = SplitMix64::new(manifest.seed);
    let mut scratch_expected = vec![0u8; IO_CHUNK_BYTES];
    let mut scratch_actual = vec![0u8; IO_CHUNK_BYTES];
    for (rel_path, size) in &plan.entries {
        verify_deterministic_file(
            &root.join(rel_path),
            *size,
            &mut content_rng,
            &mut scratch_expected,
            &mut scratch_actual,
        )?;
    }

    Ok(manifest)
}

#[cfg(feature = "json")]
fn write_manifest(path: &Path, manifest: &DatasetManifest) -> Result<(), DatasetError> {
    let json = serde_json::to_string_pretty(manifest)
        .map_err(|e| DatasetError::InvalidArgument(format!("failed to serialize manifest: {e}")))?;
    fs::write(path, json)?;
    Ok(())
}

#[cfg(not(feature = "json"))]
fn write_manifest(_path: &Path, _manifest: &DatasetManifest) -> Result<(), DatasetError> {
    Err(DatasetError::InvalidArgument(
        "json feature is required to write dataset manifests".to_string(),
    ))
}

#[cfg(feature = "json")]
fn read_manifest(path: &Path) -> Result<DatasetManifest, DatasetError> {
    let raw = fs::read_to_string(path)?;
    serde_json::from_str(&raw).map_err(|e| {
        DatasetError::VerificationFailed(format!("invalid manifest {}: {e}", path.display()))
    })
}

#[cfg(not(feature = "json"))]
fn read_manifest(_path: &Path) -> Result<DatasetManifest, DatasetError> {
    Err(DatasetError::InvalidArgument(
        "json feature is required to read dataset manifests".to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join("nexus-dataset-tests").join(name);
        if p.exists() {
            let _ = fs::remove_dir_all(&p);
        }
        p
    }

    fn collect_tree(root: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        fn walk(base: &Path, cur: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
            let mut entries: Vec<_> = fs::read_dir(cur)
                .unwrap()
                .filter_map(Result::ok)
                .map(|e| e.path())
                .collect();
            entries.sort();
            for path in entries {
                if path.file_name().and_then(|n| n.to_str()) == Some(MANIFEST_FILE_NAME) {
                    continue;
                }
                if path.is_dir() {
                    walk(base, &path, out);
                } else {
                    let rel = path.strip_prefix(base).unwrap().to_path_buf();
                    let data = fs::read(&path).unwrap();
                    out.push((rel, data));
                }
            }
        }
        let mut out = Vec::new();
        walk(root, root, &mut out);
        out
    }

    #[test]
    fn prng_is_deterministic() {
        let mut a = SplitMix64::new(42);
        let mut b = SplitMix64::new(42);
        let mut c = SplitMix64::new(43);

        let seq_a: Vec<u64> = (0..32).map(|_| a.next_u64()).collect();
        let seq_b: Vec<u64> = (0..32).map(|_| b.next_u64()).collect();
        let seq_c: Vec<u64> = (0..32).map(|_| c.next_u64()).collect();

        assert_eq!(seq_a, seq_b);
        assert_ne!(seq_a, seq_c);
    }

    #[test]
    fn available_disk_bytes_succeeds_for_temp_dir() {
        let avail = available_disk_bytes(&std::env::temp_dir()).expect("should query free space");
        assert!(avail > 0);
    }

    #[test]
    fn tiny_dataset_same_seed_produces_byte_identical_trees_and_idempotency() {
        let root_a = temp_dir("tiny_a");
        let root_b = temp_dir("tiny_b");

        let first = create_dataset(&root_a, DatasetPreset::TinyTest, 42).unwrap();
        assert!(matches!(first, DatasetCreateOutcome::Created(_)));

        let second = create_dataset(&root_a, DatasetPreset::TinyTest, 42).unwrap();
        assert!(matches!(second, DatasetCreateOutcome::AlreadyExists(_)));

        let other = create_dataset(&root_b, DatasetPreset::TinyTest, 42).unwrap();
        assert!(matches!(other, DatasetCreateOutcome::Created(_)));

        let tree_a = collect_tree(&root_a);
        let tree_b = collect_tree(&root_b);
        assert_eq!(tree_a.len(), 100);
        assert_eq!(tree_a, tree_b);

        verify_dataset(&root_a).expect("verify should pass");

        let _ = fs::remove_dir_all(&root_a);
        let _ = fs::remove_dir_all(&root_b);
    }

    #[test]
    fn tiny_dataset_different_seed_refused_and_tamper_fails_verify() {
        let root = temp_dir("tiny_conflict");
        create_dataset(&root, DatasetPreset::TinyTest, 100).unwrap();

        let conflict = create_dataset(&root, DatasetPreset::TinyTest, 200);
        assert!(matches!(conflict, Err(DatasetError::SeedConflict { .. })));

        //Tamper with a file and verify fails.
        let sample = root.join("dir_00").join("file_00.bin");
        fs::write(&sample, b"tampered").unwrap();
        let verify_err = verify_dataset(&root);
        assert!(matches!(
            verify_err,
            Err(DatasetError::VerificationFailed(_))
        ));

        let _ = fs::remove_dir_all(&root);
    }
}
