//! Types for the SBOM precursor files Cargo writes with `-Z sbom`.
//!
//! ```no_run
//! use cargo_sbom_precursor::{Sbom, SbomExt};
//!
//! let precursor = Sbom::from_path("target/debug/app.cargo-sbom.json")?;
//! println!("{} was built for {}", precursor.root_crate().id, precursor.target);
//! for dep in &precursor.root_crate().dependencies {
//!     println!("  {} ({:?})", precursor.crates[dep.index.0].id, dep.kind);
//! }
//! # Ok::<(), cargo_sbom_precursor::Error>(())
//! ```

use std::ffi::OsStr;
use std::fmt;
use std::path::{Path, PathBuf};

pub use cargo_util_schemas::core::{CrateType, PackageIdSpec};
pub use cargo_util_schemas::sbom::{
    Sbom, SbomCrate, SbomDependency, SbomDependencyType, SbomFormatVersion, SbomIndex, SbomRustc,
    SbomTargetKind,
};

/// The precursor format version for this crate
pub const FORMAT_VERSION: SbomFormatVersion = SbomFormatVersion(1);

/// Suffix Cargo appends to an artifact's path to name its precursor file.
pub const FILE_SUFFIX: &str = ".cargo-sbom.json";

/// Reads an [`Sbom`] and validates the format version is [`FORMAT_VERSION`] and every
/// crate index points inside [`Sbom::crates`].
pub trait SbomExt: Sized {
    /// Parses a precursor and checks its format version.
    fn from_slice(bytes: &[u8]) -> Result<Self, Error>;

    /// Reads and parses a precursor file.
    fn from_path(path: impl AsRef<Path>) -> Result<Self, Error>;

    /// The crate that produced the artifact.
    fn root_crate(&self) -> &SbomCrate;
}

impl SbomExt for Sbom {
    fn from_slice(bytes: &[u8]) -> Result<Self, Error> {
        let precursor: Sbom = serde_json::from_slice(bytes).map_err(Error::Json)?;
        if precursor.version != FORMAT_VERSION {
            return Err(Error::UnsupportedVersion(precursor.version.0));
        }
        if precursor.root.0 >= precursor.crates.len() {
            return Err(Error::InvalidIndex(precursor.root.0));
        }
        if let Some(dep) = precursor
            .crates
            .iter()
            .flat_map(|krate| &krate.dependencies)
            .find(|dep| dep.index.0 >= precursor.crates.len())
        {
            return Err(Error::InvalidIndex(dep.index.0));
        }
        Ok(precursor)
    }

    fn from_path(path: impl AsRef<Path>) -> Result<Self, Error> {
        let bytes = std::fs::read(path).map_err(Error::Io)?;
        Self::from_slice(&bytes)
    }

    fn root_crate(&self) -> &SbomCrate {
        &self.crates[self.root.0]
    }
}

/// The path of the precursor Cargo writes for an artifact.
pub fn path_for_artifact(artifact: impl AsRef<Path>) -> PathBuf {
    let mut path = artifact.as_ref().as_os_str().to_owned();
    path.push(FILE_SUFFIX);
    PathBuf::from(path)
}

/// The precursor paths Cargo passes to `rustc`.
pub fn paths_from_env() -> Vec<PathBuf> {
    paths_from_env_value(std::env::var_os("CARGO_SBOM_PATH").as_deref())
}

fn paths_from_env_value(value: Option<&OsStr>) -> Vec<PathBuf> {
    match value {
        Some(value) if !value.is_empty() => std::env::split_paths(value).collect(),
        _ => Vec::new(),
    }
}

#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    Io(std::io::Error),
    Json(serde_json::Error),
    /// The precursor has a format version this crate does not understand.
    UnsupportedVersion(u32),
    /// An index into [`Sbom::crates`] is out of bounds.
    InvalidIndex(usize),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(_) => write!(f, "could not read SBOM precursor"),
            Error::Json(_) => write!(f, "could not parse SBOM precursor"),
            Error::UnsupportedVersion(version) => write!(
                f,
                "unsupported SBOM precursor version {version}, expected {}",
                FORMAT_VERSION.0
            ),
            Error::InvalidIndex(index) => {
                write!(
                    f,
                    "SBOM precursor refers to crate {index}, which does not exist"
                )
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io(error) => Some(error),
            Error::Json(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artifact_path() {
        assert_eq!(
            path_for_artifact("target/debug/libfoo.rlib"),
            PathBuf::from("target/debug/libfoo.rlib.cargo-sbom.json")
        );
    }

    #[test]
    fn env_paths() {
        assert!(paths_from_env_value(None).is_empty());
        assert!(paths_from_env_value(Some(OsStr::new(""))).is_empty());
        let joined = std::env::join_paths(["a.cargo-sbom.json", "b.cargo-sbom.json"]).unwrap();
        assert_eq!(
            paths_from_env_value(Some(&joined)),
            vec![
                PathBuf::from("a.cargo-sbom.json"),
                PathBuf::from("b.cargo-sbom.json")
            ]
        );
    }
}
