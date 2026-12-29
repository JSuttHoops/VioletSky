//! Decode one complete access unit at a time. The playlist caps the chosen
//! rendition; check the coded dimensions again before decoding any slices.
use super::FORMAT;
use crate::{http::Result, image::Photo};
use rust_h264::{
    decoder::{Decoder, Frame},
    nal::{self, NalUnit, NalUnitType},
    sps::parse_sps,
};

#[derive(Clone, Copy, Default)]
struct Matrix {
    full: bool,
    hd: bool,
}
pub(super) struct Picture {
    pub frame: Frame,
    matrix: Matrix,
}
pub(super) struct Video {
    core: Decoder,
    prefix: Option<usize>,
    matrix: Option<Matrix>,
}

impl Video {
    pub fn new(config: Option<&[u8]>) -> Result<Self> {
        let mut result = Self {
            core: Decoder::new(),
            prefix: None,
            matrix: None,
        };
        if let Some(bytes) = config {
            let info = nal::parse_avcc_config(bytes).map_err(|_| FORMAT)?;
            if !matches!(info.length_size, 1 | 2 | 4) {
                return Err(FORMAT);
            }
            result.prefix = Some(info.length_size);
            for nal in info.sps_nals.iter().chain(&info.pps_nals) {
                if !matches!(nal.nal_unit_type, NalUnitType::Sps | NalUnitType::Pps) {
                    return Err(FORMAT);
                }
                result.feed(nal)?;
            }
        }
        Ok(result)
    }
    fn feed(&mut self, unit: &NalUnit<'_>) -> Result<()> {
        use NalUnitType::*;
        match unit.nal_unit_type {
            Sps => {
                let s = parse_sps(&unit.rbsp).map_err(|_| FORMAT)?;
                if !s.frame_mbs_only_flag
                    || s.chroma_format_idc != 1
                    || s.bit_depth_luma_minus8 != 0
                    || s.bit_depth_chroma_minus8 != 0
                    || s.max_num_ref_frames > 8
                    || s.pic_width_in_mbs_minus1 >= 128
                    || s.pic_height_in_map_units_minus1 >= 128
                    || (s.pic_width_in_mbs_minus1 + 1) * (s.pic_height_in_map_units_minus1 + 1)
                        > 4096
                    || s.width() < 2
                    || s.height() < 2
                {
                    return Err(FORMAT);
                }
                self.matrix = Some(Matrix {
                    full: s.video_full_range_flag,
                    hd: s.matrix_coefficients == 1,
                });
            }
            Pps | Slice | SliceIdr if self.matrix.is_none() => return Err(FORMAT),
            Pps | Slice | SliceIdr => {}
            Sei | AccessUnitDelimiter | EndOfSequence | EndOfStream | FillerData => return Ok(()),
            _ => return Err(FORMAT),
        }
        // A muxed sample contains exactly one picture, possibly many slices.
        if self.core.decode_nal(unit).map_err(|_| FORMAT)?.is_some() {
            return Err(FORMAT);
        }
        Ok(())
    }
    pub fn decode(&mut self, bytes: &[u8]) -> Result<Picture> {
        let units = if let Some(n) = self.prefix {
            let mut data = bytes;
            let mut count = 0;
            while !data.is_empty() {
                let (head, body) = data.split_at_checked(n).ok_or(FORMAT)?;
                let len = head.iter().fold(0usize, |v, &b| (v << 8) | b as usize);
                count += 1;
                if count > 256 || len == 0 {
                    return Err(FORMAT);
                }
                data = body.get(len..).ok_or(FORMAT)?;
            }
            nal::parse_avcc(bytes, n)
        } else {
            // Limit temporary NAL records even for a malformed frame.
            if bytes
                .windows(3)
                .filter(|p| *p == [0, 0, 1])
                .take(257)
                .count()
                > 256
            {
                return Err(FORMAT);
            }
            nal::parse_annex_b(bytes)
        };
        for unit in &units {
            self.feed(unit)?;
        }
        let frame = self.core.flush().ok_or(FORMAT)?;
        let matrix = self.matrix.ok_or(FORMAT)?;
        Ok(Picture { frame, matrix })
    }
}

impl Picture {
    pub fn photo(&self) -> Result<Photo> {
        let f = &self.frame;
        let (w, h) = (f.width as usize, f.height as usize);
        if !(2..=2048).contains(&w)
            || !(2..=2048).contains(&h)
            || w * h > 1_048_576
            || (w | h) & 1 != 0
            || f.bit_depth != 8
            || f.y.len() != w * h
            || f.u.len() != w * h / 4
            || f.v.len() != w * h / 4
        {
            return Err(FORMAT);
        }
        let scale = (720.0 / w as f64).min(1080.0 / h as f64).min(1.);
        let width = ((w as f64 * scale).round() as usize).max(1);
        let height = ((h as f64 * scale).round() as usize).max(1);
        let (black, ym, rv, gu, gv, bu) = match (self.matrix.full, self.matrix.hd) {
            (true, true) => (0, 256, 403, 48, 120, 475),
            (true, false) => (0, 256, 359, 88, 183, 454),
            (false, true) => (16, 298, 459, 55, 136, 541),
            (false, false) => (16, 298, 409, 100, 208, 516),
        };
        let mut px = Vec::with_capacity(width * height);
        let cv = |n: i32| (n >> 8).clamp(0, 255) as u32;
        let columns: Vec<_> = (0..width).map(|i| i * w / width).collect();
        for i in 0..height {
            let line = i * h / height;
            let uv = (line / 2) * (w / 2);
            let y = &f.y[line * w..(line + 1) * w];
            for &x in &columns {
                let c = uv + x / 2;
                let luma = (y[x] as i32 - black) * ym + 128;
                let u = f.u[c] as i32 - 128;
                let v = f.v[c] as i32 - 128;
                px.push(
                    0xff000000
                        | cv(luma + rv * v) << 16
                        | cv(luma - gu * u - gv * v) << 8
                        | cv(luma + bu * u),
                );
            }
        }
        Ok(Photo {
            w: width,
            h: height,
            px,
        })
    }
}
