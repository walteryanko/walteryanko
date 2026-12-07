use std::{fs::File, io::Write, path::Path};

// Sparse, valid PCM16 silence avoids distributing copyrighted audio or a large
// binary fixture. The decoder still reads and validates every real frame.
pub fn silence(path: &Path, sr: u32, channels: u16, frames: u32) {
    let bytes = frames * u32::from(channels) * 2;
    let mut f = File::create(path).unwrap();
    f.write_all(b"RIFF").unwrap(); f.write_all(&(36 + bytes).to_le_bytes()).unwrap();
    f.write_all(b"WAVEfmt ").unwrap(); f.write_all(&16u32.to_le_bytes()).unwrap();
    f.write_all(&1u16.to_le_bytes()).unwrap(); f.write_all(&channels.to_le_bytes()).unwrap();
    f.write_all(&sr.to_le_bytes()).unwrap(); f.write_all(&(sr * u32::from(channels) * 2).to_le_bytes()).unwrap();
    f.write_all(&(channels * 2).to_le_bytes()).unwrap(); f.write_all(&16u16.to_le_bytes()).unwrap();
    f.write_all(b"data").unwrap(); f.write_all(&bytes.to_le_bytes()).unwrap();
    f.set_len(44 + u64::from(bytes)).unwrap();
}

