//! Safe output handling for the CLI.
//!
//! Results are first written to a temporary file in the destination directory
//! and moved into place only once the whole operation has succeeded. An
//! existing destination is therefore never lost when an operation fails, and
//! `--force` replaces it atomically (on file systems where `rename` is atomic).

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Error type used by the CLI.
pub type CliError = Box<dyn std::error::Error>;

/// Rejects a destination that already exists without `--force`, a destination
/// that is a directory, and a destination that is the input file itself.
pub fn check_destination(input: &Path, output: &Path, force: bool) -> Result<(), CliError> {
    match fs::metadata(output) {
        Ok(metadata) => {
            if metadata.is_dir() {
                return Err(format!("output '{}' is a directory", output.display()).into());
            }
            if is_same_file(input, output)? {
                return Err(format!(
                    "output '{}' is the input file; choose a different output path",
                    output.display()
                )
                .into());
            }
            if !force {
                return Err(format!(
                    "refusing to overwrite existing file '{}' (use --force to replace it)",
                    output.display()
                )
                .into());
            }
            Ok(())
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("cannot inspect output '{}': {error}", output.display()).into()),
    }
}

fn is_same_file(left: &Path, right: &Path) -> Result<bool, CliError> {
    let left = fs::canonicalize(left)
        .map_err(|error| format!("cannot resolve '{}': {error}", left.display()))?;
    let right = fs::canonicalize(right)
        .map_err(|error| format!("cannot resolve '{}': {error}", right.display()))?;
    Ok(left == right)
}

/// A temporary file next to the destination, removed on drop unless committed.
pub struct PendingOutput {
    temp: PathBuf,
    destination: PathBuf,
    committed: bool,
}

impl PendingOutput {
    /// Reserves a unique temporary path in the destination directory.
    ///
    /// The temporary file itself is created by the writer (`create_new`).
    pub fn new(destination: &Path) -> Result<Self, CliError> {
        let file_name = destination
            .file_name()
            .ok_or_else(|| format!("output '{}' has no file name", destination.display()))?;
        // The timestamp only helps uniqueness; the process id and `create_new`
        // already prevent collisions, so a clock before 1970 is harmless.
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let mut temp_name = std::ffi::OsString::from(".");
        temp_name.push(file_name);
        temp_name.push(format!(".freqveil-{}-{nanos}.tmp", std::process::id()));
        let temp = destination.with_file_name(temp_name);
        Ok(Self {
            temp,
            destination: destination.to_path_buf(),
            committed: false,
        })
    }

    pub fn temp_path(&self) -> &Path {
        &self.temp
    }

    /// Creates the temporary file, readable and writable by the owner only.
    pub fn create_private(&self) -> io::Result<File> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(&self.temp)
    }

    /// Moves the temporary file to the destination.
    ///
    /// Without `force`, a hard link is used so that a destination created in
    /// the meantime is never overwritten. With `force`, `rename` replaces the
    /// destination.
    pub fn commit(mut self, force: bool) -> Result<(), CliError> {
        let destination = self.destination.clone();
        if force {
            fs::rename(&self.temp, &destination).map_err(|error| {
                format!("cannot move output to '{}': {error}", destination.display())
            })?;
        } else {
            match fs::hard_link(&self.temp, &destination) {
                Ok(()) => {
                    let _ = fs::remove_file(&self.temp);
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                    return Err(format!(
                        "refusing to overwrite existing file '{}' (use --force to replace it)",
                        destination.display()
                    )
                    .into());
                }
                // Some file systems do not support hard links: fall back to a
                // checked rename. The remaining race window is documented.
                Err(_) => {
                    if destination.exists() {
                        return Err(format!(
                            "refusing to overwrite existing file '{}' (use --force to replace it)",
                            destination.display()
                        )
                        .into());
                    }
                    fs::rename(&self.temp, &destination).map_err(|error| {
                        format!("cannot move output to '{}': {error}", destination.display())
                    })?;
                }
            }
        }
        self.committed = true;
        Ok(())
    }
}

impl Drop for PendingOutput {
    fn drop(&mut self) {
        if !self.committed {
            let _ = fs::remove_file(&self.temp);
        }
    }
}
