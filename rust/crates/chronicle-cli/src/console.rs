//! The one place that writes to standard output and standard error.

use std::io::{self, BufWriter, Write};

/// Standard output and standard error, held for the whole run. Writing returns its failure, where
/// `println!` panics: a closed pipe ends a run, it is not a bug (conventions.md R4).
pub(crate) struct Console<'a> {
    out: BufWriter<Box<dyn Write + 'a>>,
    err: Box<dyn Write + 'a>,
}

impl<'a> Console<'a> {
    pub(crate) fn new(out: impl Write + 'a, err: impl Write + 'a) -> Self {
        Self {
            out: BufWriter::new(Box::new(out)),
            err: Box::new(err),
        }
    }

    /// Standard output. It is buffered: call [`flush`](Self::flush) when the run ends.
    pub(crate) fn out(&mut self) -> &mut dyn Write {
        &mut self.out
    }

    /// Standard error, once everything written to standard output so far is out, so that the two
    /// keep their order on a terminal.
    pub(crate) fn err(&mut self) -> io::Result<&mut dyn Write> {
        self.out.flush()?;
        Ok(&mut self.err)
    }

    /// Standard error, when standard output can no longer be written.
    pub(crate) fn err_only(&mut self) -> &mut dyn Write {
        &mut self.err
    }

    pub(crate) fn flush(&mut self) -> io::Result<()> {
        self.out.flush()?;
        self.err.flush()
    }
}
