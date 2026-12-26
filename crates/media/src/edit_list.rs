//! Cap the playback duration of a staged FFmpeg MOV/MP4 copy. Input -t selects
//! by decode order, so packets needed as B-frame references can extend beyond
//! the out point. Keep those packets and limit the presentation edit instead.

use std::fs::OpenOptions;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::Path;
use std::time::Duration;

const MAX_MOVIE_BOX: u64 = 64 * 1024 * 1024;

pub(crate) fn cap_duration(path: &Path, length: Duration) -> io::Result<()> {
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let end = file.metadata()?.len();
    let mut offset = 0;
    while offset < end {
        file.seek(SeekFrom::Start(offset))?;
        let mut header = [0; 16];
        file.read_exact(&mut header[..8])?;
        if header[..4] == [0, 0, 0, 1] {
            file.read_exact(&mut header[8..])?;
        }
        let (size, header_len) = atom_size(&header, end - offset)?;
        if &header[4..8] == b"moov" {
            let length_bytes = size - header_len;
            if length_bytes > MAX_MOVIE_BOX {
                return Err(invalid());
            }
            let mut movie = vec![0; length_bytes as usize];
            file.read_exact(&mut movie)?;
            cap_movie(&mut movie, length)?;
            file.seek(SeekFrom::Start(offset + header_len))?;
            file.write_all(&movie)?;
            return Ok(());
        }
        offset += size;
    }
    Err(invalid())
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Cannot verify the trimmed MP4 edit list")
}

fn atom_size(header: &[u8], remaining: u64) -> io::Result<(u64, u64)> {
    let (size, header_len) = match read_int(header, 0, 4)? {
        0 => (remaining, 8),
        1 => (read_int(header, 8, 8)?, 16),
        size => (size, 8),
    };
    if (header_len..=remaining).contains(&size) {
        Ok((size, header_len))
    } else {
        Err(invalid())
    }
}

fn atoms(data: &[u8], range: Range<usize>, kind: &[u8; 4]) -> io::Result<Vec<Range<usize>>> {
    let mut found = Vec::new();
    let mut offset = range.start;
    while offset < range.end {
        let bytes = &data[offset..range.end];
        let (size, header_len) = atom_size(bytes, bytes.len() as u64)?;
        let next = offset + size as usize;
        if bytes.get(4..8) == Some(kind) {
            found.push(offset + header_len as usize..next);
        }
        offset = next;
    }
    Ok(found)
}

fn read_int(data: &[u8], offset: usize, width: usize) -> io::Result<u64> {
    let bytes = data.get(offset..offset + width).ok_or_else(invalid)?;
    Ok(bytes.iter().fold(0, |value, byte| (value << 8) | u64::from(*byte)))
}

fn write_int(data: &mut [u8], offset: usize, width: usize, value: u64) {
    data[offset..offset + width].copy_from_slice(&value.to_be_bytes()[8 - width..]);
}

fn field_width(atom: &[u8]) -> io::Result<usize> {
    match atom.first() {
        Some(0) => Ok(4),
        Some(1) => Ok(8),
        _ => Err(invalid()),
    }
}

fn cap_field(atom: &mut [u8], offset: usize, width: usize, cap: u64) -> io::Result<()> {
    let value = read_int(atom, offset, width)?;
    if value > cap {
        write_int(atom, offset, width, cap);
    }
    Ok(())
}

fn cap_movie(movie: &mut [u8], length: Duration) -> io::Result<()> {
    let root = 0..movie.len();
    let header = atoms(movie, root.clone(), b"mvhd")?.into_iter().next().ok_or_else(invalid)?;
    let header = &mut movie[header];
    let width = field_width(header)?;
    let timescale_offset = 4 + 2 * width;
    let timescale = read_int(header, timescale_offset, 4)?;
    let cap = (length.as_nanos() * u128::from(timescale) / 1_000_000_000)
        .try_into().map_err(|_| invalid())?;
    if cap == 0 {
        return Err(invalid());
    }
    cap_field(header, timescale_offset + 4, width, cap)?;

    for track in atoms(movie, root, b"trak")? {
        let header = atoms(movie, track.clone(), b"tkhd")?.into_iter().next().ok_or_else(invalid)?;
        let header = &mut movie[header];
        let width = field_width(header)?;
        let duration_offset = 12 + 2 * width;
        if read_int(header, duration_offset, width)? <= cap {
            continue;
        }
        cap_field(header, duration_offset, width, cap)?;
        let edits = atoms(movie, track, b"edts")?.into_iter().next().ok_or_else(invalid)?;
        let list = atoms(movie, edits, b"elst")?.into_iter().next().ok_or_else(invalid)?;
        let list = &mut movie[list];
        let width = field_width(list)?;
        let stride = 2 * width + 4;
        let count = read_int(list, 4, 4)? as usize;
        if count == 0 || count > list.len().saturating_sub(8) / stride {
            return Err(invalid());
        }
        let mut remaining = cap;
        for i in 0..count {
            let offset = 8 + i * stride;
            let duration = read_int(list, offset, width)?;
            if duration > remaining {
                if remaining == 0 {
                    // Entries after the out point are outside the movie timeline.
                    write_int(list, 4, 4, i as u64);
                    break;
                }
                write_int(list, offset, width, remaining);
            }
            remaining = remaining.saturating_sub(duration);
        }
    }
    Ok(())
}
