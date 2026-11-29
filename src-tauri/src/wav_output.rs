use std::io::{self, BufWriter, Write};
use std::path::Path;
use tempfile::NamedTempFile;

pub struct PcmWriter<'a> {
    file: BufWriter<&'a mut std::fs::File>,
    bits: u16,
    remaining: usize,
}

impl PcmWriter<'_> {
    pub fn samples(&mut self, samples: &[f32]) -> io::Result<()> {
        self.remaining = self
            .remaining
            .checked_sub(samples.len())
            .ok_or_else(|| io::Error::other("Too many samples for WAV header"))?;
        for &sample in samples {
            let value = sample.clamp(-1.0, 1.0);
            if self.bits == 16 {
                self.file
                    .write_all(&((value * 32767.0).round() as i16).to_le_bytes())?;
            } else {
                self.file
                    .write_all(&((value * 8388607.0).round() as i32).to_le_bytes()[..3])?;
            }
        }
        Ok(())
    }
}

pub fn write(
    path: &Path,
    rate: u32,
    channels: u16,
    bits: u16,
    frames: usize,
    emit: impl FnOnce(&mut PcmWriter<'_>) -> io::Result<()>,
) -> Result<(), String> {
    if !matches!(bits, 16 | 24) || !matches!(channels, 1 | 2) || !(8000..=192000).contains(&rate) {
        return Err("Unsupported WAV output format".into());
    }
    let align = channels * (bits / 8);
    let size = frames
        .checked_mul(usize::from(align))
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n <= u32::MAX - 37)
        .ok_or("Output exceeds RIFF size limit")?;
    let folder = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let write_file = || -> io::Result<()> {
        let mut staged = NamedTempFile::new_in(folder)?;
        let mut file = BufWriter::new(staged.as_file_mut());
        file.write_all(b"RIFF")?;
        let padding = size % 2;
        file.write_all(&(36 + size + padding).to_le_bytes())?;
        file.write_all(b"WAVEfmt ")?;
        file.write_all(&16u32.to_le_bytes())?;
        file.write_all(&1u16.to_le_bytes())?;
        file.write_all(&channels.to_le_bytes())?;
        file.write_all(&rate.to_le_bytes())?;
        file.write_all(&(rate * u32::from(align)).to_le_bytes())?;
        file.write_all(&align.to_le_bytes())?;
        file.write_all(&bits.to_le_bytes())?;
        file.write_all(b"data")?;
        file.write_all(&size.to_le_bytes())?;
        let mut writer = PcmWriter {
            file,
            bits,
            remaining: frames * usize::from(channels),
        };
        emit(&mut writer)?;
        if writer.remaining != 0 {
            return Err(io::Error::other("Incomplete WAV"));
        }
        if padding != 0 {
            writer.file.write_all(&[0])?;
        }
        writer.file.flush()?;
        drop(writer);
        staged.as_file().sync_all()?;
        staged.persist(path)?;
        Ok(())
    };
    write_file().map_err(|e| format!("Cannot render {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_render_preserves_previous_file() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("take.wav");
        std::fs::write(&output, b"previous take").unwrap();
        assert!(write(&output, 48000, 2, 16, 2, |writer| writer.samples(&[0.1])).is_err());
        assert_eq!(std::fs::read(&output).unwrap(), b"previous take");
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    }
}
