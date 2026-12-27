use std::io::{self, Read, Write};

#[path = "test_lock.rs"]
mod lock;
pub use lock::lock;

/// A reader that serves `head` and then fails, like a disk that goes away
/// mid-file. Lets a test reach the non-recoverable read error path.
pub fn broken_after(head: &'static str) -> Box<dyn Read> {
    struct Broken;
    impl Read for Broken {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::other("disk gone"))
        }
    }
    Box::new(io::Cursor::new(head.as_bytes()).chain(Broken))
}

/// A writer that accepts everything until it is asked to write a chunk that
/// contains `needle`, and then fails like a closed pipe. Lets a test make one
/// specific output call fail. `failing_flush` builds one whose flush fails.
pub struct FailOn {
    pub needle: Option<&'static str>,
    pub fail_flush: bool,
    pub written: Vec<u8>,
}

impl FailOn {
    pub fn new(needle: &'static str) -> Self {
        FailOn {
            needle: Some(needle),
            fail_flush: false,
            written: Vec::new(),
        }
    }

    /// A writer that accepts every write but fails to flush.
    pub fn failing_flush() -> Self {
        FailOn {
            needle: None,
            fail_flush: true,
            written: Vec::new(),
        }
    }
}

fn closed_pipe() -> io::Error {
    io::Error::from(io::ErrorKind::BrokenPipe)
}

impl Write for FailOn {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let text = String::from_utf8_lossy(buf);
        if self.needle.is_some_and(|needle| text.contains(needle)) {
            return Err(closed_pipe());
        }
        self.written.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.fail_flush {
            return Err(closed_pipe());
        }
        Ok(())
    }
}

#[test]
fn fail_on_fails_only_on_the_needle() {
    let mut w = FailOn::new("boom");
    w.write_all(b"fine").unwrap();
    assert!(w.write_all(b"a boom").is_err());
    w.flush().unwrap();
    assert_eq!(w.written, b"fine");
}

#[test]
fn broken_after_serves_the_head_then_fails() {
    let mut r = broken_after("abc");
    let mut buf = [0u8; 8];
    assert_eq!(r.read(&mut buf).unwrap(), 3);
    assert!(r.read(&mut buf).is_err());
}

#[test]
fn failing_flush_accepts_writes_but_not_flush() {
    let mut f = FailOn::failing_flush();
    f.write_all(b"anything").unwrap();
    assert!(f.flush().is_err());
    assert_eq!(f.written, b"anything");
}
