//! What a [`RegionFile`](super::RegionFile) reads and writes its bytes through.
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
};

/// What a region file's bytes are kept in: the file, or in tests a disk that
/// loses what was not synced when the power goes (`tests::sim`).
pub(super) enum Disk {
    File(File),
    #[cfg(test)]
    Sim(super::tests::sim::Handle),
}
impl Disk {
    pub(super) fn sync_data(&self) -> io::Result<()> {
        match self {
            Self::File(file) => file.sync_data(),
            #[cfg(test)]
            Self::Sim(sim) => sim.sync_data(),
        }
    }
}
impl Read for Disk {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::File(file) => file.read(buf),
            #[cfg(test)]
            Self::Sim(sim) => sim.read(buf),
        }
    }
}
impl Disk {
    /// Read into `buf` at `offset`: `pread` on Unix leaves the handle's
    /// position alone, while Windows' `seek_read` moves it to the end of what
    /// was read, so only Unix saves the seek. Elsewhere, and on the test disk,
    /// it seeks and reads as before, so the bytes and their order are the same
    /// either way.
    pub(super) fn read_at(&mut self, buf: &mut [u8], offset: u64) -> io::Result<usize> {
        match self {
            Self::File(file) => {
                #[cfg(unix)]
                {
                    std::os::unix::fs::FileExt::read_at(file, buf, offset)
                }
                #[cfg(windows)]
                {
                    std::os::windows::fs::FileExt::seek_read(file, buf, offset)
                }
                #[cfg(not(any(unix, windows)))]
                {
                    file.seek(SeekFrom::Start(offset))?;
                    file.read(buf)
                }
            }
            #[cfg(test)]
            Self::Sim(sim) => {
                sim.seek(SeekFrom::Start(offset))?;
                sim.read(buf)
            }
        }
    }

    /// Fill `buf` from `offset`, looping over short reads the way
    /// `Read::read_exact` does: `UnexpectedEof` when the file ends first.
    #[cfg(test)]
    pub(super) fn read_exact_at(&mut self, mut buf: &mut [u8], mut offset: u64) -> io::Result<()> {
        while !buf.is_empty() {
            match self.read_at(buf, offset) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(n) => {
                    buf = &mut buf[n..];
                    offset += n as u64;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
}
impl Write for Disk {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Self::File(file) => file.write(buf),
            #[cfg(test)]
            Self::Sim(sim) => sim.write(buf),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::File(file) => file.flush(),
            #[cfg(test)]
            Self::Sim(_) => Ok(()),
        }
    }
}
impl Seek for Disk {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        match self {
            Self::File(file) => file.seek(pos),
            #[cfg(test)]
            Self::Sim(sim) => sim.seek(pos),
        }
    }
}
