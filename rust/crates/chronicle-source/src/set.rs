//! Where text is read from (decisions.md D38).

use std::{
    collections::BTreeMap,
    error::Error,
    fmt, fs, io,
    path::{Component, Path, PathBuf},
};

/// A set of texts, each under a path. The base reads text through this, never straight from disk.
///
/// The set does not know what the texts hold: it lists everything, and the caller chooses. It is
/// shared between threads, so files can be read in parallel.
pub trait SourceSet: Send + Sync {
    /// The path of every source, sorted. A listed path need not be readable text: a set may name a
    /// link to a directory or a special file, and [`read`](Self::read) then says what is wrong.
    fn list(&self) -> Result<Vec<PathBuf>, SourceSetError>;

    /// The text of one source. A path the set does not hold is a [`SourceSetError::Read`] of kind
    /// [`io::ErrorKind::NotFound`].
    fn read(&self, path: &Path) -> Result<String, SourceSetError>;
}

/// Why a [`SourceSet`] could not list or read its sources.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceSetError {
    /// The set's root is neither a file nor a directory.
    NotFound { path: PathBuf },
    /// A directory could not be listed.
    List {
        path: PathBuf,
        kind: io::ErrorKind,
        reason: String,
    },
    /// A source could not be read, or is not UTF-8 ([`io::ErrorKind::InvalidData`]).
    Read {
        path: PathBuf,
        kind: io::ErrorKind,
        reason: String,
    },
}

impl SourceSetError {
    /// Reading a path that is not in the set.
    fn not_held(path: &Path) -> Self {
        Self::Read {
            path: path.to_owned(),
            kind: io::ErrorKind::NotFound,
            reason: "no source has this path".to_owned(),
        }
    }
}

impl fmt::Display for SourceSetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound { path } => {
                write!(f, "{}: path is not a file or directory", path.display())
            }
            Self::List { path, .. } => write!(f, "{}: could not read directory", path.display()),
            Self::Read { path, .. } => write!(f, "{}: could not read file", path.display()),
        }
    }
}

impl Error for SourceSetError {}

/// The files on disk at a root: one file, or every file under a directory.
///
/// Paths are the root joined with the place below it, so `models` lists `models/orders.sql`, and
/// that is also how `read` takes them: a path that is not the root or below it is not in the set.
/// This is decided from the path alone, so a link below the root is read wherever it leads.
///
/// `list` gives everything that is not a directory. A link to a directory is listed, not
/// followed, and so is a special file such as a socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskSources {
    root: PathBuf,
}

impl DiskSources {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Whether `path` is the root or is written as a place below it.
    fn holds(&self, path: &Path) -> bool {
        path.strip_prefix(&self.root).is_ok_and(|below| {
            below
                .components()
                .all(|component| matches!(component, Component::Normal(_)))
        })
    }
}

impl SourceSet for DiskSources {
    fn list(&self) -> Result<Vec<PathBuf>, SourceSetError> {
        if self.root.is_file() {
            return Ok(vec![self.root.clone()]);
        }
        if !self.root.is_dir() {
            return Err(SourceSetError::NotFound {
                path: self.root.clone(),
            });
        }
        let mut pending = vec![self.root.clone()];
        let mut files = Vec::new();
        while let Some(directory) = pending.pop() {
            let failed = |error: io::Error| SourceSetError::List {
                path: directory.clone(),
                kind: error.kind(),
                reason: error.to_string(),
            };
            for entry in fs::read_dir(&directory).map_err(failed)? {
                let entry = entry.map_err(failed)?;
                if entry.file_type().map_err(failed)?.is_dir() {
                    pending.push(entry.path());
                } else {
                    files.push(entry.path());
                }
            }
        }
        files.sort();
        Ok(files)
    }

    fn read(&self, path: &Path) -> Result<String, SourceSetError> {
        if !self.holds(path) {
            return Err(SourceSetError::not_held(path));
        }
        fs::read_to_string(path).map_err(|error| SourceSetError::Read {
            path: path.to_owned(),
            kind: error.kind(),
            reason: error.to_string(),
        })
    }
}

/// Texts held in memory: fixtures, and files a tool generated.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InMemorySources {
    texts: BTreeMap<PathBuf, String>,
}

impl<P: Into<PathBuf>, T: Into<String>> FromIterator<(P, T)> for InMemorySources {
    /// The last text given for a path is the one kept.
    fn from_iter<I: IntoIterator<Item = (P, T)>>(sources: I) -> Self {
        Self {
            texts: sources
                .into_iter()
                .map(|(path, text)| (path.into(), text.into()))
                .collect(),
        }
    }
}

impl SourceSet for InMemorySources {
    fn list(&self) -> Result<Vec<PathBuf>, SourceSetError> {
        Ok(self.texts.keys().cloned().collect())
    }

    fn read(&self, path: &Path) -> Result<String, SourceSetError> {
        self.texts
            .get(path)
            .cloned()
            .ok_or_else(|| SourceSetError::not_held(path))
    }
}

#[cfg(test)]
mod tests {
    use crate::{InMemorySources, SourceSet, SourceSetError};
    use std::{
        io,
        path::{Path, PathBuf},
    };

    #[test]
    fn an_in_memory_set_lists_its_paths_in_order_and_reads_each() {
        let sources: InMemorySources = [("b.sql", "two"), ("a/z.sql", "one"), ("notes.txt", "n")]
            .into_iter()
            .collect();
        assert_eq!(
            sources.list(),
            Ok(["a/z.sql", "b.sql", "notes.txt"]
                .map(PathBuf::from)
                .to_vec())
        );
        assert_eq!(sources.read(Path::new("a/z.sql")), Ok("one".to_owned()));
        assert_eq!(sources.read(Path::new("b.sql")), Ok("two".to_owned()));
    }

    #[test]
    fn reading_a_path_the_set_does_not_hold_names_the_path() {
        let sources = InMemorySources::default();
        assert_eq!(sources.list(), Ok(Vec::new()));
        let error = sources.read(Path::new("a.sql")).unwrap_err();
        assert!(
            matches!(
                &error,
                SourceSetError::Read { path, kind: io::ErrorKind::NotFound, .. }
                    if path == Path::new("a.sql")
            ),
            "{error:?}"
        );
    }

    /// The path an error names and what it says after it. Exhaustive, so that a new variant does
    /// not compile until it is handled here (conventions.md R11).
    fn named(error: &SourceSetError) -> (&Path, &'static str) {
        match error {
            SourceSetError::NotFound { path } => (path, "path is not a file or directory"),
            SourceSetError::List { path, .. } => (path, "could not read directory"),
            SourceSetError::Read { path, .. } => (path, "could not read file"),
        }
    }

    #[test]
    fn display_names_the_path_and_leaves_out_the_reason() {
        let path = PathBuf::from("a.sql");
        let (kind, reason) = (io::ErrorKind::PermissionDenied, "denied".to_owned());
        for error in [
            SourceSetError::NotFound { path: path.clone() },
            SourceSetError::List {
                path: path.clone(),
                kind,
                reason: reason.clone(),
            },
            SourceSetError::Read { path, kind, reason },
        ] {
            let (path, problem) = named(&error);
            assert_eq!(error.to_string(), format!("{}: {problem}", path.display()));
        }
    }

    #[test]
    fn a_set_can_be_shared_between_threads() {
        fn assert_shared<T: Send + Sync + ?Sized>() {}
        assert_shared::<dyn SourceSet>();
        assert_shared::<SourceSetError>();
    }
}
