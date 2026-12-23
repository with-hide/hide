//! The lines a bot's room keeps, in one private file of a fixed size at most
//! that only the room's process reads: whoever comes later hears them from
//! the room, so the file's form is no contract with another build.
//!
//! The file is a ring. A line is a side byte, its length and its bytes, put
//! after the one before it, past the file's end at its beginning; its number
//! is one more than the one before. A [`Place`] names a line by its number
//! and by how many bytes were ever put before it, so places compare and
//! never repeat, and only this module turns one into an offset. When the last
//! line kept is let go the file is cut to nothing, so a room at rest holds
//! no disk.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};

use hide_holder_protocol::room::{Line, Side};

/// A line's side and length, before its bytes.
const HEADER: u64 = 5;

/// Where a line is, or where the next one goes.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Place {
    pub number: u64,
    at: u64,
}

pub struct Kept {
    file: File,
    cap: u64,
    /// The bytes ever put before the file's first one.
    origin: u64,
    /// The oldest line kept.
    start: Place,
    /// Where the next line goes, and the number it gets.
    end: Place,
}

impl Kept {
    /// Keeps lines in `file`, a new one, of at most `cap` bytes. The first
    /// line is number 1.
    pub fn new(file: File, cap: u64) -> Self {
        let first = Place { number: 1, at: 0 };
        Self {
            file,
            cap,
            origin: 0,
            start: first,
            end: first,
        }
    }

    pub fn start(&self) -> Place {
        self.start
    }

    pub fn end(&self) -> Place {
        self.end
    }

    /// The bytes the lines kept take.
    pub fn held(&self) -> u64 {
        self.end.at - self.start.at
    }

    /// Whether a line of `length` bytes fits beside the ones kept.
    pub fn fits(&self, length: usize) -> bool {
        self.held() + HEADER + length as u64 <= self.cap
    }

    /// Puts a line that [fits](Self::fits) after the others.
    pub fn push(&mut self, side: Side, bytes: &[u8]) -> io::Result<()> {
        assert!(self.fits(bytes.len()), "a line is put only where it fits");
        let mut line = Vec::with_capacity(HEADER as usize + bytes.len());
        line.push(side.code());
        line.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        line.extend_from_slice(bytes);
        let (offset, first) = self.span(self.end.at, line.len());
        self.file.seek(SeekFrom::Start(offset))?;
        self.file.write_all(&line[..first])?;
        if first < line.len() {
            self.file.seek(SeekFrom::Start(0))?;
            self.file.write_all(&line[first..])?;
        }
        self.end = Place {
            number: self.end.number + 1,
            at: self.end.at + line.len() as u64,
        };
        Ok(())
    }

    /// The line at `place`, one of those kept, and the place after it.
    pub fn read(&mut self, place: Place) -> io::Result<(Line, Place)> {
        let (side, after) = self.header(place)?;
        let mut bytes = vec![0; (after.at - place.at - HEADER) as usize];
        self.fill(place.at + HEADER, &mut bytes)?;
        let line = Line {
            number: place.number,
            side,
            bytes,
        };
        Ok((line, after))
    }

    /// Who wrote the line at `place`, and the place after it.
    pub fn header(&mut self, place: Place) -> io::Result<(Side, Place)> {
        debug_assert!(self.start <= place && place < self.end, "a line kept");
        let mut header = [0; HEADER as usize];
        self.fill(place.at, &mut header)?;
        let length = u32::from_le_bytes([header[1], header[2], header[3], header[4]]);
        let side = Side::from_code(header[0]);
        let after = Place {
            number: place.number + 1,
            at: place.at + HEADER + u64::from(length),
        };
        match side {
            Some(side) if after.at <= self.end.at => Ok((side, after)),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the lines kept do not read back as they were written",
            )),
        }
    }

    /// The place of line `number`, or the nearest to it of those kept and
    /// the next one.
    pub fn place(&mut self, number: u64) -> io::Result<Place> {
        let mut place = if number >= self.end.number {
            self.end
        } else {
            self.start
        };
        while place.number < number && place < self.end {
            place = self.header(place)?.1;
        }
        Ok(place)
    }

    /// Lets every line before `place` go.
    pub fn let_go(&mut self, place: Place) -> io::Result<()> {
        if place <= self.start {
            return Ok(());
        }
        self.start = place;
        if self.start == self.end {
            self.origin = self.end.at;
            self.file.set_len(0)?;
        }
        Ok(())
    }

    /// Where the bytes at `at` begin in the file, and how many of `length`
    /// come before the ring turns.
    fn span(&self, at: u64, length: usize) -> (u64, usize) {
        let offset = (at - self.origin) % self.cap;
        let first = (self.cap - offset).min(length as u64);
        (offset, first as usize)
    }

    fn fill(&mut self, at: u64, bytes: &mut [u8]) -> io::Result<()> {
        let (offset, first) = self.span(at, bytes.len());
        let (before, after) = bytes.split_at_mut(first);
        self.file.seek(SeekFrom::Start(offset))?;
        self.file.read_exact(before)?;
        if !after.is_empty() {
            self.file.seek(SeekFrom::Start(0))?;
            self.file.read_exact(after)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(cap: u64) -> Kept {
        Kept::new(tempfile::tempfile().unwrap(), cap)
    }

    fn all(kept: &mut Kept) -> Vec<Line> {
        let mut place = kept.start();
        let mut lines = Vec::new();
        while place < kept.end() {
            let (line, after) = kept.read(place).unwrap();
            lines.push(line);
            place = after;
        }
        lines
    }

    /// Lines of every length up to past half the ring go in and out of it
    /// many times round: each reads back whole under its own number, the file
    /// never passes its cap, and one that does not fit is told so.
    #[test]
    fn lines_read_back_whole_and_in_order_however_often_the_file_turns() {
        const CAP: u64 = 97;
        let mut kept = kept(CAP);
        let mut expected = std::collections::VecDeque::new();
        let mut turned = 0;
        for number in 1..=600u64 {
            let bytes = vec![number as u8; (number * 7 % 61) as usize];
            let side = if number % 3 == 0 {
                Side::Hided
            } else {
                Side::Program
            };
            while !kept.fits(bytes.len()) {
                let oldest = kept.start();
                let after = kept.header(oldest).unwrap().1;
                kept.let_go(after).unwrap();
                expected.pop_front();
                turned += 1;
            }
            kept.push(side, &bytes).unwrap();
            expected.push_back(Line {
                number,
                side,
                bytes,
            });
            assert_eq!(expected, all(&mut kept), "after line {number}");
            assert!(kept.held() <= CAP);
            assert!(kept.file.metadata().unwrap().len() <= CAP);
        }
        assert!(turned > 100, "the ring never turned");
        let nearest = |kept: &mut Kept, number| kept.place(number).unwrap().number;
        let (first, next) = (kept.start().number, kept.end().number);
        assert_eq!(nearest(&mut kept, 1), first);
        assert_eq!(nearest(&mut kept, first + 1), first + 1);
        assert_eq!(nearest(&mut kept, next), next);
        assert_eq!(nearest(&mut kept, u64::MAX), next);
    }

    #[test]
    fn letting_the_last_line_go_leaves_no_byte_on_the_disk_and_keeps_counting() {
        let mut kept = kept(64);
        for _ in 0..3 {
            kept.push(Side::Program, b"0123456789").unwrap();
        }
        let second = kept.place(2).unwrap();
        kept.let_go(second).unwrap();
        // Letting go again of what is gone changes nothing.
        kept.let_go(second).unwrap();
        assert_eq!(kept.start().number, 2);
        kept.let_go(kept.end()).unwrap();
        assert_eq!(kept.file.metadata().unwrap().len(), 0);
        assert_eq!(kept.held(), 0);
        kept.push(Side::Hided, b"next").unwrap();
        assert_eq!(kept.file.metadata().unwrap().len(), HEADER + 4);
        let lines = all(&mut kept);
        assert_eq!(lines.len(), 1);
        assert_eq!((lines[0].number, &lines[0].bytes[..]), (4, &b"next"[..]));
    }
}
