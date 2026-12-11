//! Giải mã file âm thanh thành mono f32 bằng symphonia (cùng bộ codec với rainglass-audio).

use std::fs::File;
use std::path::Path;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

use crate::Error;

/// Giải mã toàn bộ file, trộn các kênh về mono. Trả về (mẫu, tần số lấy mẫu gốc).
pub fn decode_mono(path: &Path) -> Result<(Vec<f32>, u32), Error> {
    let file = File::open(path).map_err(Error::Io)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe().probe(
        &hint,
        mss,
        FormatOptions::default(),
        MetadataOptions::default(),
    )?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or(Error::NoAudioTrack)?;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or(Error::NoAudioTrack)?;
    let sample_rate = params.sample_rate.ok_or(Error::NoAudioTrack)?;
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())?;

    let mut mono = Vec::new();
    let mut inter = Vec::new();
    while let Some(packet) = format.next_packet()? {
        if packet.track_id != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(buf) => {
                buf.copy_to_vec_interleaved::<f32>(&mut inter);
                let ch = buf.spec().channels().count().max(1);
                mono.extend(
                    inter
                        .chunks_exact(ch)
                        .map(|f| f.iter().sum::<f32>() / ch as f32),
                );
            }
            // Gói hỏng: bỏ qua như rainglass-audio.
            Err(SymError::DecodeError(_)) => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok((mono, sample_rate))
}
