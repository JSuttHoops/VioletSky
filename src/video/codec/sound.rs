//! AAC-LC to the phone's 48 kHz signed stereo PCM stream.
use super::{Packet, FORMAT};
use crate::http::Result;
use symphonia_codec_aac::AacDecoder;
use symphonia_core::{
    audio::{AudioBufferRef, Channels, Signal},
    codecs::{CodecParameters, Decoder, DecoderOptions, CODEC_TYPE_AAC},
    formats::Packet as Encoded,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct AudioFormat {
    pub rate: u32,
    channels: u8,
}
impl AudioFormat {
    pub fn parse(object: u8, index: u8, channels: u8) -> Result<Self> {
        let rates = [
            96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000,
        ];
        let rate = *rates.get(index as usize).ok_or(FORMAT)?;
        if object != 2 || !matches!(channels, 1 | 2) {
            return Err(FORMAT);
        }
        Ok(Self { rate, channels })
    }
}

pub(super) struct Sound {
    decoder: AacDecoder,
    rate: u32,
    phase: usize,
    pcm: Vec<u8>,
}
impl Sound {
    pub fn new(format: AudioFormat) -> Result<Self> {
        let mut params = CodecParameters::new();
        params.codec = CODEC_TYPE_AAC;
        params
            .with_sample_rate(format.rate)
            .with_channels(if format.channels == 1 {
                Channels::FRONT_CENTRE
            } else {
                Channels::FRONT_LEFT | Channels::FRONT_RIGHT
            });
        let decoder =
            AacDecoder::try_new(&params, &DecoderOptions::default()).map_err(|_| FORMAT)?;
        Ok(Self {
            decoder,
            rate: format.rate,
            phase: 0,
            pcm: Vec::with_capacity(4608),
        })
    }
    pub fn decode(&mut self, packet: Packet) -> Result<&[u8]> {
        let encoded = Encoded::new_from_boxed_slice(0, 0, 1024, packet.bytes.into_boxed_slice());
        let AudioBufferRef::F32(samples) = self.decoder.decode(&encoded).map_err(|_| FORMAT)?
        else {
            return Err(FORMAT);
        };
        let n = samples.frames();
        if n == 0 || n > 1024 || !matches!(samples.spec().channels.count(), 1 | 2) {
            return Err(FORMAT);
        }
        let left = samples.chan(0);
        let right = if samples.spec().channels.count() == 1 {
            left
        } else {
            samples.chan(1)
        };
        self.pcm.clear();
        // An integer phase retained across AAC frames avoids accumulating
        // timing error from rounding each 44.1 kHz frame independently.
        while self.phase < n * 48000 {
            let i = self.phase / 48000;
            let next = (i + 1).min(n - 1);
            let mix = (self.phase % 48000) as f32 / 48000.;
            for channel in [left, right] {
                let v = channel[i] + (channel[next] - channel[i]) * mix;
                self.pcm
                    .extend_from_slice(&((v * 32768.) as i16).to_le_bytes());
            }
            self.phase += self.rate as usize;
        }
        self.phase -= n * 48000;
        Ok(&self.pcm)
    }
}
