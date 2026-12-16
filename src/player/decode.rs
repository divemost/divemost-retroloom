//! Demux short local previews in memory. Keep compressed access units, never a
//! movie's worth of expanded video frames. All codec calls run on the worker.
use super::*;
use openh264::{
    OpenH264API,
    decoder::{DecodedYUV, Decoder, DecoderConfig, Flush},
    formats::YUVSource,
};
use symphonia::core::{
    codecs::video::well_known::{
        CODEC_ID_H264, extra_data::VIDEO_EXTRA_DATA_ID_AVC_DECODER_CONFIG,
    },
    formats::{TrackType, probe::Hint},
    io::MediaSourceStream,
};

const INVALID: &str = "Cannot decode this clip";
const UNSUPPORTED: &str = "Inline playback needs H.264";
const LIMIT: &str = "Clip exceeds preview limits";
type Result<T> = std::result::Result<T, &'static str>;

pub struct Audio {
    rate: u32,
    channels: usize,
    samples: Vec<i16>,
}
impl Audio {
    pub fn output(self, clock: SharedClock) -> Option<miniaudio::Device> {
        use miniaudio::{Device, DeviceConfig, DeviceType, Format};
        let mut config = DeviceConfig::new(DeviceType::Playback);
        config.playback_mut().set_format(Format::S16);
        config.playback_mut().set_channels(self.channels as u32);
        config.set_sample_rate(self.rate);
        let mut device = Device::new(None, &config).ok()?;
        if device.context().backend() == miniaudio::Backend::Null {
            return None;
        }
        let mut cursor = 0;
        device.set_data_callback(move |_, out, _| {
            let buffer = out.as_samples_mut::<i16>();
            buffer.fill(0);
            let Ok(c) = clock.try_lock() else { return };
            if !c.playing() || c.muted {
                return;
            }
            let at = (c.position() * self.rate as f64) as usize * self.channels;
            // Keep consecutive buffers contiguous, realigning after a seek or stall.
            if at.abs_diff(cursor) > self.rate as usize * self.channels / 20 {
                cursor = at;
            }
            if let Some(samples) = self.samples.get(cursor..) {
                let n = samples.len().min(buffer.len());
                buffer[..n].copy_from_slice(&samples[..n]);
                cursor += n;
            }
        });
        device.start().ok()?;
        Some(device)
    }
}

struct Sample {
    time: f64,
    key: bool,
    data: Vec<u8>,
}
pub struct Clip {
    samples: Vec<Sample>,
    pub audio: Option<Audio>,
    pub duration: f64,
    header: Vec<u8>,
}

// MP4 stores length-prefixed NAL units. OpenH264 expects Annex B start codes.
fn nal<'a>(input: &mut &'a [u8], width: usize) -> Result<&'a [u8]> {
    let (length, rest) = input.split_at_checked(width).ok_or(INVALID)?;
    let len = length.iter().fold(0usize, |n, &b| (n << 8) | b as usize);
    let (bytes, next) = rest.split_at_checked(len).ok_or(INVALID)?;
    if bytes.is_empty() {
        return Err(INVALID);
    }
    *input = next;
    Ok(bytes)
}
fn config(raw: &[u8]) -> Result<(usize, Vec<u8>)> {
    let mut input = raw.get(5..).ok_or(INVALID)?;
    let width = (raw[4] & 3) as usize + 1;
    let mut header = vec![];
    for mask in [31, 255] {
        let (&len, rest) = input.split_first().ok_or(INVALID)?;
        input = rest;
        for _ in 0..len & mask {
            header.extend_from_slice(&[0, 0, 0, 1]);
            header.extend_from_slice(nal(&mut input, 2)?);
        }
    }
    Ok((width, header))
}

pub fn parse(bytes: Vec<u8>, clock: &SharedClock) -> Result<Clip> {
    let source = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
    let mut format = symphonia::default::get_probe()
        .probe(&Hint::new(), source, Default::default(), Default::default())
        .map_err(|_| INVALID)?;
    let track = format.default_track(TrackType::Video).ok_or(UNSUPPORTED)?;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.video())
        .filter(|p| p.codec == CODEC_ID_H264)
        .ok_or(UNSUPPORTED)?;
    if !valid_dimensions(
        params.width.unwrap_or(0) as usize,
        params.height.unwrap_or(0) as usize,
    ) {
        return Err(LIMIT);
    }
    let raw = params
        .extra_data
        .iter()
        .find(|v| v.id == VIDEO_EXTRA_DATA_ID_AVC_DECODER_CONFIG)
        .ok_or(INVALID)?;
    let (width, header) = config(&raw.data)?;
    let video_id = track.id;
    let base = track.time_base.ok_or(INVALID)?;
    let unit = base.numer.get() as f64 / base.denom.get() as f64;
    let mut audio = format.default_track(TrackType::Audio).and_then(|track| {
        let params = track.codec_params.as_ref()?.audio()?;
        let base = track.time_base?;
        let dec = symphonia::default::get_codecs()
            .make_audio_decoder(params, &Default::default())
            .ok()?;
        Some((
            track.id,
            dec,
            base.numer.get() as f64 / base.denom.get() as f64,
        ))
    });
    let mut clip = Clip {
        samples: vec![],
        header,
        duration: 0.,
        audio: None,
    };
    let mut total = 0;
    let mut ticks = 0u64;
    let mut stored = 0;
    while let Some(packet) = format.next_packet().map_err(|_| INVALID)? {
        if clock.lock().unwrap().closed {
            return Err("Stopped");
        }
        total += packet.data.len();
        if total > 128 << 20 {
            return Err(LIMIT);
        }
        if packet.track_id == video_id {
            let mut input = &packet.data[..];
            let mut data = Vec::with_capacity(input.len());
            let mut key = false;
            while !input.is_empty() {
                let bytes = nal(&mut input, width)?;
                key |= bytes[0] & 31 == 5;
                data.extend_from_slice(&[0, 0, 0, 1]);
                data.extend_from_slice(bytes);
                if data.len() > 8 << 20 {
                    return Err(LIMIT);
                }
            }
            stored += data.len();
            if stored > 128 << 20 {
                return Err(LIMIT);
            }
            clip.samples.push(Sample {
                time: clip.duration,
                key,
                data,
            });
            ticks = ticks.checked_add(packet.dur.get()).ok_or(LIMIT)?;
            clip.duration = ticks as f64 * unit;
            if clip.duration > 300. || clip.samples.len() > 36_000 {
                return Err(LIMIT);
            }
        } else if let Some((id, decoder, unit)) = &mut audio
            && packet.track_id == *id
            // A packet that fails to decode leaves a gap, filled by the next one's timestamp.
            && let Ok(buf) = decoder.decode(&packet)
        {
            let channels = buf.spec().channels().count();
            let rate = buf.spec().rate();
            let pcm = clip.audio.get_or_insert_with(|| Audio {
                channels,
                rate,
                samples: vec![],
            });
            let start = audio_start(pcm.samples.len(), packet.pts.get(), *unit, rate, channels);
            let new_len = start.saturating_add(buf.samples_interleaved());
            if !(1..=2).contains(&channels)
                || !(8000..=48000).contains(&rate)
                || channels != pcm.channels
                || rate != pcm.rate
                || new_len > 30_000_000
            {
                audio = None;
                clip.audio = None;
            } else {
                pcm.samples.resize(new_len, 0);
                buf.copy_to_slice_interleaved(&mut pcm.samples[start..]);
            }
        }
    }
    if clip.duration <= 0. {
        return Err(INVALID);
    }
    Ok(clip)
}

/// Where a decoded audio buffer goes: at its presentation time, so a lost packet
/// becomes silence instead of pulling the rest of the sound ahead of the picture.
/// Gaps under 20 ms are timestamp jitter and are ignored.
fn audio_start(len: usize, pts: i64, unit: f64, rate: u32, channels: usize) -> usize {
    let at = (pts.max(0) as f64 * unit * rate as f64) as usize * channels;
    if at > len + rate as usize * channels / 50 {
        at
    } else {
        len
    }
}

fn valid_dimensions(w: usize, h: usize) -> bool {
    w > 0 && h > 0 && w <= 2048 && h <= 2048 && w * h <= 1920 * 1080
}

fn pixels(image: &DecodedYUV<'_>) -> Result<ColorImage> {
    let (w, h) = image.dimensions();
    if !valid_dimensions(w, h) {
        return Err(LIMIT);
    }
    let mut rgb = vec![0; w * h * 3];
    image.write_rgb8(&mut rgb);
    Ok(ColorImage::from_rgb([w, h], &rgb))
}

fn decoder() -> Result<Decoder> {
    Decoder::with_api_config(
        OpenH264API::from_source(),
        DecoderConfig::new().flush_after_decode(Flush::NoFlush),
    )
    .map_err(|_| INVALID)
}

/// The decoder emits pictures in presentation order, sometimes several
/// packets behind the input. Restart at an IDR for backward and long seeks.
pub fn stream(
    clip: Clip,
    clock: &SharedClock,
    requests: mpsc::Receiver<f64>,
    mut emit: impl FnMut(ColorImage) -> bool,
) -> Result<()> {
    let mut codec = decoder()?;
    let mut input = 0;
    let mut output = 0;
    let mut last = None;
    let mut tail = std::collections::VecDeque::new();
    while let Ok(time) = requests.recv() {
        let target = clip
            .samples
            .partition_point(|s| s.time <= time)
            .saturating_sub(1);
        if last == Some(target) {
            continue;
        }
        if target < output || target > output + 30 {
            let key = clip.samples[..=target]
                .iter()
                .rposition(|s| s.key)
                .unwrap_or(0);
            if target < output || key > input {
                input = key;
                output = key;
                tail.clear();
                codec = decoder()?;
            }
        }
        while output <= target {
            if clock.lock().unwrap().closed {
                return Ok(());
            }
            if let Some(sample) = clip.samples.get(input) {
                let mut packet = vec![];
                if sample.key || input == 0 {
                    packet.extend_from_slice(&clip.header);
                }
                packet.extend_from_slice(&sample.data);
                input += 1;
                let Some(image) = codec.decode(&packet).map_err(|_| INVALID)? else {
                    continue;
                };
                if output == target && !emit(pixels(&image)?) {
                    return Ok(());
                }
            } else {
                if tail.is_empty() {
                    for image in codec.flush_remaining().map_err(|_| INVALID)? {
                        if tail.len() >= 16 {
                            return Err(LIMIT);
                        }
                        tail.push_back(pixels(&image)?);
                    }
                }
                let image = tail.pop_front().ok_or(INVALID)?;
                if output == target && !emit(image) {
                    return Ok(());
                }
            }
            output += 1;
        }
        last = Some(target);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn h264_and_aac_seek_forward_backward_and_flush() {
        let clock = SharedClock::default();
        let clip = parse(
            include_bytes!("../../tests/fixtures/preview.mp4").to_vec(),
            &clock,
        )
        .unwrap();
        assert!((clip.duration - 1.2).abs() < 0.01);
        let audio = clip.audio.as_ref().unwrap();
        assert!(audio.samples.iter().any(|&s| s != 0));
        let seconds = audio.samples.len() as f64 / (audio.rate as f64 * audio.channels as f64);
        assert!((seconds - clip.duration).abs() < 0.15, "{seconds}");
        let (tx, rx) = mpsc::channel();
        for t in [0., 0.4, 1.19, 0., 0.4] {
            tx.send(t).unwrap();
        }
        drop(tx);
        let mut frames = vec![];
        stream(clip, &clock, rx, |image| {
            frames.push(image);
            true
        })
        .unwrap();
        assert_eq!(frames.len(), 5);
        assert_eq!(frames[0].resolution(), [128, 72]);
        assert_ne!(frames[0].pixels(), frames[2].pixels());
        assert_eq!(frames[0].pixels(), frames[3].pixels());
        assert_eq!(frames[1].pixels(), frames[4].pixels());
    }
    #[test]
    fn lost_audio_packets_become_silence_not_drift() {
        // 48 kHz stereo, time base 1/48000: a packet at 0.5 s after 0.25 s of sound.
        let unit = 1. / 48000.;
        assert_eq!(audio_start(24_000, 24_000, unit, 48000, 2), 48_000);
        // Small jitter and the encoder's negative priming timestamp don't move it.
        assert_eq!(audio_start(48_000, 24_100, unit, 48000, 2), 48_000);
        assert_eq!(audio_start(0, -1024, unit, 48000, 2), 0);
    }

    #[test]
    fn unsupported_codec_and_malformed_nals_are_rejected() {
        let bytes = include_bytes!("../../tests/fixtures/blank.mp4").to_vec();
        assert!(parse(bytes, &SharedClock::default()).is_err());
        assert!(config(&[1, 2, 3, 4, 255, 1, 1]).is_err());
        assert!(nal(&mut &[0, 255, 1][..], 2).is_err());
        assert!(nal(&mut &[0, 0][..], 2).is_err());
    }
}
