//! Zstandard decompression and `--patch-from` raw-dictionary delta application (`libzstd`).

use std::io::{Cursor, Read};

/// Decompresses a standalone Zstandard stream, rejecting outputs larger than `max_out` bytes.
pub fn decompress_zst(input: &[u8], max_out: u64) -> Result<Vec<u8>, String> {
    decode_with_optional_dict(input, None, max_out)
}

/// Applies a Zstandard patch produced by `zstd --patch-from=<base> <target> -o <patch.zst>`.
/// Supports `--long` window logs up to 28 (256 MiB) for full AppImage deltas.
pub fn apply_zstd_patch(base: &[u8], patch: &[u8], max_out: u64) -> Result<Vec<u8>, String> {
    decode_with_optional_dict(patch, Some(base), max_out)
}

fn decode_with_optional_dict(
    input: &[u8],
    raw_dict: Option<&[u8]>,
    max_out: u64,
) -> Result<Vec<u8>, String> {
    if input.is_empty() {
        return Err("Compressed update payload is empty.".into());
    }
    let mut decoder = match raw_dict {
        Some(dict) => zstd::stream::read::Decoder::with_dictionary(Cursor::new(input), dict)
            .map_err(|e| format!("Failed to initialize zstd delta decoder: {e}"))?,
        None => zstd::stream::read::Decoder::with_buffer(Cursor::new(input))
            .map_err(|e| format!("Failed to initialize zstd decoder: {e}"))?,
    };
    decoder
        .window_log_max(28)
        .map_err(|e| format!("Failed to configure zstd window log: {e}"))?;

    let mut out = Vec::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = decoder
            .read(&mut buf)
            .map_err(|e| format!("Zstd decompression failed: {e}"))?;
        if n == 0 {
            break;
        }
        if (out.len() as u64).saturating_add(n as u64) > max_out {
            return Err("Decompressed update payload exceeds expected size limit.".into());
        }
        out.extend_from_slice(&buf[..n]);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn decompresses_real_zstd_stream_and_applies_patch_from_delta() {
        if Command::new("zstd").arg("--version").output().is_err() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let base_path = dir.path().join("base.bin");
        let target_path = dir.path().join("target.bin");
        let zst_path = dir.path().join("target.zst");
        let delta_path = dir.path().join("delta.zst");

        let mut base = vec![0u8; 256 * 1024];
        for (i, b) in base.iter_mut().enumerate() {
            *b = ((i * 31 + 7) % 251) as u8;
        }
        let mut target = base.clone();
        for b in &mut target[4096..8192] {
            *b ^= 0x5A;
        }
        target.extend_from_slice(b"shadowless-0.4.1-tail-marker");

        std::fs::write(&base_path, &base).unwrap();
        std::fs::write(&target_path, &target).unwrap();

        let status = Command::new("zstd")
            .args(["-q", "-f", "-19"])
            .arg(&target_path)
            .arg("-o")
            .arg(&zst_path)
            .status()
            .unwrap();
        assert!(status.success());

        let status = Command::new("zstd")
            .args(["-q", "-f", "-19", "--long=27"])
            .arg(format!("--patch-from={}", base_path.display()))
            .arg(&target_path)
            .arg("-o")
            .arg(&delta_path)
            .status()
            .unwrap();
        assert!(status.success());

        let zst_bytes = std::fs::read(&zst_path).unwrap();
        let delta_bytes = std::fs::read(&delta_path).unwrap();
        assert!(delta_bytes.len() < zst_bytes.len(), "delta should be smaller than full zst");

        let full_decoded = decompress_zst(&zst_bytes, target.len() as u64).unwrap();
        assert_eq!(full_decoded, target);

        let patched = apply_zstd_patch(&base, &delta_bytes, target.len() as u64).unwrap();
        assert_eq!(patched, target);

        assert!(decompress_zst(&zst_bytes, 1024).is_err());
    }
}
