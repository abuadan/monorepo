//! Where text is read from (decisions.md D38).

use crate::IoCause;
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
    /// Every source, and every place that could not be searched for more. A listed path need not be
    /// readable text: a set may name a link to a directory or a special file, and
    /// [`read`](Self::read) then says what is wrong.
    fn list(&self) -> Listing;

    /// The text of one source. A path the set does not hold is a [`SourceSetError::Read`] of kind
    /// [`io::ErrorKind::NotFound`].
    fn read(&self, path: &Path) -> Result<String, SourceSetError>;
}

/// What [`SourceSet::list`] found. A place that cannot be searched does not hide the others, so a
/// listing with problems may lack sources, and holds all that could be found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[must_use]
pub struct Listing {
    /// The path of every source found, sorted.
    pub paths: Vec<PathBuf>,
    /// Why there may be more: a root that is not there, or directories that could not be read.
    pub problems: Vec<SourceSetError>,
}

/// Why a [`SourceSet`] could not list or read its sources.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceSetError {
    /// The set's root is neither a file nor a directory.
    NotFound { path: PathBuf },
    /// A directory could not be listed.
    List { path: PathBuf, source: IoCause },
    /// A source could not be read, or is not UTF-8 ([`io::ErrorKind::InvalidData`]).
    Read { path: PathBuf, source: IoCause },
}

impl SourceSetError {
    /// Reading a path that is not in the set.
    fn not_held(path: &Path) -> Self {
        Self::Read {
            path: path.to_owned(),
            source: io::Error::new(io::ErrorKind::NotFound, "no source has this path").into(),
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

impl Error for SourceSetError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::NotFound { .. } => None,
            Self::List { source, .. } | Self::Read { source, .. } => Some(&**source),
        }
    }
}

/// The files on disk at a root: one file, or every file under a directory.
///
/// Paths are the root joined with the place below it, so `models` lists `models/orders.sql`, and
/// that is also how `read` takes them: a path that is not the root or below it is not in the set.
/// This is decided from the path alone, so a link below the root is read wherever it leads.
///
/// `list` gives everything that is not a directory. A link to a directory is listed, not
/// followed, and so is a special file such as a socket. A directory that cannot be read is one of
/// the listing's problems.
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
    fn list(&self) -> Listing {
        let mut listing = Listing::default();
        if self.root.is_file() {
            listing.paths.push(self.root.clone());
            return listing;
        }
        if !self.root.is_dir() {
            listing.problems.push(SourceSetError::NotFound {
                path: self.root.clone(),
            });
            return listing;
        }
        let mut pending = vec![self.root.clone()];
        while let Some(directory) = pending.pop() {
            if let Err(error) = list_directory(&directory, &mut listing.paths, &mut pending) {
                listing.problems.push(SourceSetError::List {
                    path: directory,
                    source: error.into(),
                });
            }
        }
        listing.paths.sort();
        listing
    }

    fn read(&self, path: &Path) -> Result<String, SourceSetError> {
        if !self.holds(path) {
            return Err(SourceSetError::not_held(path));
        }
        fs::read_to_string(path).map_err(|error| SourceSetError::Read {
            path: path.to_owned(),
            source: error.into(),
        })
    }
}

/// Adds what `directory` holds to `files` and `directories`, up to the first entry that cannot be
/// read.
fn list_directory(
    directory: &Path,
    files: &mut Vec<PathBuf>,
    directories: &mut Vec<PathBuf>,
) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            directories.push(entry.path());
        } else {
            files.push(entry.path());
        }
    }
    Ok(())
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
    fn list(&self) -> Listing {
        Listing {
            paths: self.texts.keys().cloned().collect(),
            problems: Vec::new(),
        }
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
    use crate::{InMemorySources, IoCause, Listing, SourceSet, SourceSetError};
    use std::{
        error::Error,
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
            Listing {
                paths: ["a/z.sql", "b.sql", "notes.txt"]
                    .map(PathBuf::from)
                    .to_vec(),
                problems: Vec::new(),
            }
        );
        assert_eq!(sources.read(Path::new("a/z.sql")), Ok("one".to_owned()));
        assert_eq!(sources.read(Path::new("b.sql")), Ok("two".to_owned()));
    }

    #[test]
    fn reading_a_path_the_set_does_not_hold_names_the_path() {
        let sources = InMemorySources::default();
        assert_eq!(sources.list(), Listing::default());
        let error = sources.read(Path::new("a.sql")).unwrap_err();
        assert!(
            matches!(
                &error,
                SourceSetError::Read { path, source }
                    if path == Path::new("a.sql") && source.kind() == io::ErrorKind::NotFound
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
    fn display_names_the_path_and_leaves_the_cause_to_source() {
        let path = PathBuf::from("a.sql");
        let denied = IoCause::from(io::Error::new(io::ErrorKind::PermissionDenied, "denied"));
        for (error, cause) in [
            (SourceSetError::NotFound { path: path.clone() }, None),
            (
                SourceSetError::List {
                    path: path.clone(),
                    source: denied.clone(),
                },
                Some("denied"),
            ),
            (
                SourceSetError::Read {
                    path,
                    source: denied,
                },
                Some("denied"),
            ),
        ] {
            let (path, problem) = named(&error);
            assert_eq!(error.to_string(), format!("{}: {problem}", path.display()));
            assert_eq!(error.source().map(ToString::to_string).as_deref(), cause);
        }
    }

    #[test]
    fn a_set_can_be_shared_between_threads() {
        fn assert_shared<T: Send + Sync + ?Sized>() {}
        assert_shared::<dyn SourceSet>();
        assert_shared::<SourceSetError>();
    }
}
