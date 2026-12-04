//! Asynchronous in-memory WAV sound playback with PCM 16-bit volume scaling.

use std::sync::Mutex;

use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FLAGS, SND_MEMORY, SND_NODEFAULT};
use windows::core::PCWSTR;

use crate::error::ShellError;

/// Parsed metadata for a validated PCM 16-bit WAV buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WavInfo {
    /// Number of audio channels (for example 1 for mono, 2 for stereo).
    pub channels: u16,
    /// Sample rate in Hz (for example 48_000).
    pub sample_rate: u32,
    /// Bits per sample (always 16 for validated buffers).
    pub bits_per_sample: u16,
    /// Byte offset of the `data` chunk payload inside the WAV buffer.
    pub data_offset: usize,
    /// Byte length of the `data` chunk payload.
    pub data_len: usize,
}

/// Validates a RIFF/WAVE buffer and returns its format and `data` chunk location.
///
/// Rejects any WAV whose format is not uncompressed PCM (`audio_format == 1`) with
/// 16 bits per sample.
pub fn parse_pcm16_wav(wav: &[u8]) -> Result<WavInfo, ShellError> {
    if wav.len() < 12 {
        return Err(ShellError::InvalidWav(
            "WAV buffer is shorter than the 12-byte RIFF header".into(),
        ));
    }
    if &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return Err(ShellError::InvalidWav(
            "WAV buffer does not start with RIFF/WAVE header".into(),
        ));
    }

    let riff_size = u32::from_le_bytes([wav[4], wav[5], wav[6], wav[7]]) as usize;
    if riff_size < 4 {
        return Err(ShellError::InvalidWav(
            "RIFF chunk size is too small".into(),
        ));
    }
    let riff_end = 8usize
        .checked_add(riff_size)
        .filter(|&end| end <= wav.len())
        .ok_or_else(|| {
            ShellError::InvalidWav("RIFF chunk size exceeds WAV buffer length".into())
        })?;

    let mut fmt_info: Option<(u16, u32, u16)> = None; // (channels, sample_rate, block_align)
    let mut data_chunk: Option<(usize, usize)> = None;

    let mut offset = 12usize;
    while offset + 8 <= riff_end {
        let chunk_id = &wav[offset..offset + 4];
        let chunk_size = u32::from_le_bytes([
            wav[offset + 4],
            wav[offset + 5],
            wav[offset + 6],
            wav[offset + 7],
        ]) as usize;
        let payload_start = offset + 8;
        let payload_end = payload_start
            .checked_add(chunk_size)
            .filter(|&end| end <= riff_end)
            .ok_or_else(|| {
                ShellError::InvalidWav("WAV subchunk extends past RIFF payload".into())
            })?;

        if chunk_id == b"fmt " {
            if chunk_size < 16 {
                return Err(ShellError::InvalidWav(
                    "WAV fmt chunk is shorter than 16 bytes".into(),
                ));
            }
            let fmt = &wav[payload_start..payload_end];
            let audio_format = u16::from_le_bytes([fmt[0], fmt[1]]);
            if audio_format != 1 {
                return Err(ShellError::InvalidWav(format!(
                    "unsupported WAV audio format {audio_format}; expected PCM (1)"
                )));
            }
            let channels = u16::from_le_bytes([fmt[2], fmt[3]]);
            if channels == 0 {
                return Err(ShellError::InvalidWav(
                    "WAV channel count must be at least 1".into(),
                ));
            }
            let sample_rate = u32::from_le_bytes([fmt[4], fmt[5], fmt[6], fmt[7]]);
            if sample_rate == 0 {
                return Err(ShellError::InvalidWav(
                    "WAV sample rate must be non-zero".into(),
                ));
            }
            let block_align = u16::from_le_bytes([fmt[12], fmt[13]]);
            let bits_per_sample = u16::from_le_bytes([fmt[14], fmt[15]]);
            if bits_per_sample != 16 {
                return Err(ShellError::InvalidWav(format!(
                    "unsupported WAV bit depth {bits_per_sample}; expected 16-bit PCM"
                )));
            }
            let expected_align = channels
                .checked_mul(2)
                .ok_or_else(|| ShellError::InvalidWav("WAV channel count overflow".into()))?;
            if block_align != expected_align {
                return Err(ShellError::InvalidWav(format!(
                    "invalid WAV block align {block_align}; expected {expected_align}"
                )));
            }
            fmt_info = Some((channels, sample_rate, block_align));
        } else if chunk_id == b"data" {
            if !chunk_size.is_multiple_of(2) {
                return Err(ShellError::InvalidWav(
                    "WAV 16-bit data chunk size must be even".into(),
                ));
            }
            data_chunk = Some((payload_start, chunk_size));
        }

        // RIFF chunks are padded to an even byte boundary.
        let pad = chunk_size & 1;
        offset = match payload_end.checked_add(pad) {
            Some(next) if next <= riff_end => next,
            _ => break,
        };
    }

    let (channels, sample_rate, block_align) =
        fmt_info.ok_or_else(|| ShellError::InvalidWav("WAV is missing a fmt chunk".into()))?;
    let (data_offset, data_len) =
        data_chunk.ok_or_else(|| ShellError::InvalidWav("WAV is missing a data chunk".into()))?;

    if !data_len.is_multiple_of(usize::from(block_align)) {
        return Err(ShellError::InvalidWav(
            "WAV data length is not a multiple of block alignment".into(),
        ));
    }

    Ok(WavInfo {
        channels,
        sample_rate,
        bits_per_sample: 16,
        data_offset,
        data_len,
    })
}

/// Returns a copy of a PCM 16-bit WAV buffer with its sample amplitude scaled by `volume`
/// (0 to 100; values above 100 are clamped to 100).
///
/// The RIFF/WAVE header and all non-sample chunks are preserved verbatim.
pub fn scale_wav_volume(wav: &[u8], volume: u8) -> Result<Vec<u8>, ShellError> {
    let info = parse_pcm16_wav(wav)?;
    let vol = i32::from(volume.min(100));

    let mut out = wav.to_vec();
    let samples = &mut out[info.data_offset..info.data_offset + info.data_len];

    if vol == 100 {
        return Ok(out);
    }
    if vol == 0 {
        samples.fill(0);
        return Ok(out);
    }

    let (pairs, _) = samples.as_chunks_mut::<2>();
    for sample_bytes in pairs {
        let sample = i16::from_le_bytes(*sample_bytes);
        let scaled = ((i32::from(sample) * vol) / 100)
            .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
        *sample_bytes = scaled.to_le_bytes();
    }

    Ok(out)
}

/// Packs bytes into a 2-byte aligned buffer so its address can be passed safely as `PCWSTR`
/// to `PlaySoundW` with `SND_MEMORY`.
fn pack_aligned_u16(bytes: &[u8]) -> Box<[u16]> {
    let mut words = Vec::with_capacity(bytes.len().div_ceil(2));
    let (pairs, remainder) = bytes.as_chunks::<2>();
    for &pair in pairs {
        words.push(u16::from_le_bytes(pair));
    }
    if let Some(&last) = remainder.first() {
        words.push(u16::from_le_bytes([last, 0]));
    }
    words.into_boxed_slice()
}

/// Asynchronous in-memory sound player for recorder confirmation and error cues.
///
/// Keeps the scaled WAV buffer alive for as long as `PlaySoundW` plays it asynchronously,
/// and stops active playback before replacing or dropping the buffer.
pub struct Sounds {
    saved_wav: &'static [u8],
    error_wav: &'static [u8],
    active: Mutex<Option<Box<[u16]>>>,
}

impl Sounds {
    /// Creates a sound player from embedded PCM 16-bit WAV byte slices.
    pub fn new(saved_wav: &'static [u8], error_wav: &'static [u8]) -> Self {
        Self {
            saved_wav,
            error_wav,
            active: Mutex::new(None),
        }
    }

    /// Plays the save confirmation sound asynchronously at `volume` (0 to 100).
    pub fn play_saved(&self, volume: u8) {
        self.play_wav(self.saved_wav, volume);
    }

    /// Plays the error sound asynchronously at `volume` (0 to 100).
    pub fn play_error(&self, volume: u8) {
        self.play_wav(self.error_wav, volume);
    }

    fn play_wav(&self, raw: &'static [u8], volume: u8) {
        if volume == 0 {
            return;
        }

        let scaled = match scale_wav_volume(raw, volume) {
            Ok(buf) => buf,
            Err(err) => {
                tracing::warn!(%err, "failed to scale WAV sound for playback");
                return;
            }
        };
        let aligned = pack_aligned_u16(&scaled);

        let mut guard = self.active.lock().unwrap_or_else(|e| e.into_inner());

        // Stop any currently playing async sound before dropping the previous buffer so
        // winmm never reads freed memory.
        if guard.is_some() {
            // SAFETY: Passing `PCWSTR::null()` to `PlaySoundW` synchronously stops any active
            // waveform sound in this process before returning.
            let _ = unsafe { PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0)) };
        }

        let slot = guard.insert(aligned);
        let ptr = slot.as_ptr();

        // SAFETY: `ptr` points to a valid 2-byte aligned RIFF/WAVE buffer owned by `self.active`
        // that remains at a fixed heap address (`Box<[u16]>`) until the next `PlaySoundW(NULL)`
        // stop call in `play_wav` or `Drop`.
        let ok = unsafe { PlaySoundW(PCWSTR(ptr), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
        if !ok.as_bool() {
            tracing::warn!("PlaySoundW failed to start asynchronous playback");
            *guard = None;
        }
    }
}

impl Drop for Sounds {
    fn drop(&mut self) {
        let guard = self.active.get_mut().unwrap_or_else(|e| e.into_inner());
        if guard.is_some() {
            // SAFETY: Stops any in-flight `SND_ASYNC` playback before the backing buffer is freed.
            let _ = unsafe { PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0)) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_wav(
        audio_format: u16,
        channels: u16,
        sample_rate: u32,
        bits_per_sample: u16,
        extra_chunk: Option<(&[u8; 4], &[u8])>,
        data_bytes: &[u8],
    ) -> Vec<u8> {
        let block_align = channels * (bits_per_sample / 8);
        let byte_rate = sample_rate * u32::from(block_align);

        let mut body = Vec::new();
        body.extend_from_slice(b"WAVE");

        // fmt chunk (16 bytes)
        body.extend_from_slice(b"fmt ");
        body.extend_from_slice(&16u32.to_le_bytes());
        body.extend_from_slice(&audio_format.to_le_bytes());
        body.extend_from_slice(&channels.to_le_bytes());
        body.extend_from_slice(&sample_rate.to_le_bytes());
        body.extend_from_slice(&byte_rate.to_le_bytes());
        body.extend_from_slice(&block_align.to_le_bytes());
        body.extend_from_slice(&bits_per_sample.to_le_bytes());

        if let Some((id, payload)) = extra_chunk {
            body.extend_from_slice(id);
            body.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            body.extend_from_slice(payload);
            if payload.len() % 2 == 1 {
                body.push(0);
            }
        }

        // data chunk
        body.extend_from_slice(b"data");
        body.extend_from_slice(&(data_bytes.len() as u32).to_le_bytes());
        body.extend_from_slice(data_bytes);

        let mut wav = Vec::with_capacity(8 + body.len());
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(body.len() as u32).to_le_bytes());
        wav.extend_from_slice(&body);
        wav
    }

    fn samples_to_bytes(samples: &[i16]) -> Vec<u8> {
        let mut out = Vec::with_capacity(samples.len() * 2);
        for &s in samples {
            out.extend_from_slice(&s.to_le_bytes());
        }
        out
    }

    fn read_samples(wav: &[u8]) -> Vec<i16> {
        let info = parse_pcm16_wav(wav).expect("valid PCM 16-bit WAV");
        wav[info.data_offset..info.data_offset + info.data_len]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&c| i16::from_le_bytes(c))
            .collect()
    }

    #[test]
    fn volume_scaling_zero_fifty_hundred_keeps_valid_header() {
        let original_samples = [0i16, 1000, -1000, 20_000, -20_000, i16::MAX, i16::MIN];
        let wav = make_wav(
            1,
            1,
            48_000,
            16,
            Some((b"LIST", b"fn8!")),
            &samples_to_bytes(&original_samples),
        );
        let original_info = parse_pcm16_wav(&wav).unwrap();

        // Volume 0 => exact silence, header unchanged and valid.
        let silent = scale_wav_volume(&wav, 0).unwrap();
        assert_eq!(parse_pcm16_wav(&silent).unwrap(), original_info);
        assert_eq!(
            &silent[..original_info.data_offset],
            &wav[..original_info.data_offset]
        );
        assert_eq!(read_samples(&silent), vec![0; original_samples.len()]);

        // Volume 100 => exact original samples, header unchanged and valid.
        let full = scale_wav_volume(&wav, 100).unwrap();
        assert_eq!(parse_pcm16_wav(&full).unwrap(), original_info);
        assert_eq!(full, wav);
        assert_eq!(read_samples(&full), original_samples);

        // Volume > 100 clamps to 100 without overflow.
        let clamped = scale_wav_volume(&wav, 250).unwrap();
        assert_eq!(clamped, wav);

        // Volume 50 => halves every sample, header unchanged and valid.
        let half = scale_wav_volume(&wav, 50).unwrap();
        assert_eq!(parse_pcm16_wav(&half).unwrap(), original_info);
        assert_eq!(
            &half[..original_info.data_offset],
            &wav[..original_info.data_offset]
        );
        assert_eq!(
            read_samples(&half),
            vec![0, 500, -500, 10_000, -10_000, 16_383, -16_384]
        );
    }

    #[test]
    fn volume_scaling_handles_odd_length_extra_chunk_with_pad_byte() {
        let samples = [4000i16, -4000];
        let wav = make_wav(
            1,
            2,
            44_100,
            16,
            Some((b"JUNK", b"odd")),
            &samples_to_bytes(&samples),
        );
        let scaled = scale_wav_volume(&wav, 50).unwrap();
        assert_eq!(read_samples(&scaled), vec![2000, -2000]);
    }

    #[test]
    fn non_pcm_or_non_16bit_wav_is_rejected() {
        let data = samples_to_bytes(&[1000, -1000]);

        // IEEE float (format tag 3), 32-bit.
        let float_wav = make_wav(3, 1, 48_000, 32, None, &[0u8; 8]);
        assert!(matches!(
            scale_wav_volume(&float_wav, 50),
            Err(ShellError::InvalidWav(_))
        ));

        // ADPCM (format tag 2), 16-bit.
        let adpcm_wav = make_wav(2, 1, 48_000, 16, None, &data);
        assert!(matches!(
            scale_wav_volume(&adpcm_wav, 50),
            Err(ShellError::InvalidWav(_))
        ));

        // PCM 8-bit.
        let pcm8_wav = make_wav(1, 1, 48_000, 8, None, &[128u8; 4]);
        assert!(matches!(
            scale_wav_volume(&pcm8_wav, 50),
            Err(ShellError::InvalidWav(_))
        ));

        // PCM 24-bit.
        let pcm24_wav = make_wav(1, 1, 48_000, 24, None, &[0u8; 6]);
        assert!(matches!(
            scale_wav_volume(&pcm24_wav, 50),
            Err(ShellError::InvalidWav(_))
        ));

        // Not a RIFF/WAVE header.
        assert!(matches!(
            scale_wav_volume(b"OggSnotawavfile123456", 50),
            Err(ShellError::InvalidWav(_))
        ));

        // Truncated buffer.
        let valid = make_wav(1, 1, 48_000, 16, None, &data);
        assert!(matches!(
            scale_wav_volume(&valid[..valid.len() - 2], 50),
            Err(ShellError::InvalidWav(_))
        ));
    }

    #[test]
    fn sounds_constructor_stores_assets_without_playing() {
        static DUMMY: [u8; 0] = [];
        let _sounds = Sounds::new(&DUMMY, &DUMMY);
    }
}
