use crate::coding::{Decode, Encode, OptionExt};
use crate::{
    skip_trailing_padding, Any, Atom, Buf, BufMut, Ccst, DecodeMaybe, Error, FourCC, Result,
};

use super::{Btrt, Colr, Pasp, Spatial, Taic, Visual};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Av01 {
    pub visual: Visual,
    pub av1c: Av1c,
    pub btrt: Option<Btrt>,
    pub ccst: Option<Ccst>,
    pub colr: Vec<Colr>,
    pub pasp: Option<Pasp>,
    pub taic: Option<Taic>,
    pub spatial: Option<Box<Spatial>>,
}

impl Atom for Av01 {
    const KIND: FourCC = FourCC::new(b"av01");

    fn decode_body<B: Buf>(buf: &mut B) -> Result<Self> {
        let visual = Visual::decode(buf)?;

        let mut av1c = None;
        let mut btrt = None;
        let mut ccst = None;
        let mut colr = Vec::new();
        let mut pasp = None;
        let mut taic = None;
        let mut spatial = None;
        while let Some(atom) = Any::decode_maybe(buf)? {
            match atom {
                Any::Av1c(atom) => av1c.insert_once(atom)?,
                Any::Btrt(atom) => btrt.insert_once(atom)?,
                Any::Ccst(atom) => ccst.insert_once(atom)?,
                Any::Colr(atom) => colr.push(atom),
                Any::Pasp(atom) => pasp.insert_once(atom)?,
                Any::Taic(atom) => taic.insert_once(atom)?,
                atom => Spatial::decode_child::<Self>(&mut spatial, atom)?,
            }
        }
        skip_trailing_padding(buf);

        Ok(Av01 {
            visual,
            av1c: av1c.ok_or(Error::MissingBox(Av1c::KIND))?,
            btrt,
            ccst,
            colr,
            pasp,
            taic,
            spatial,
        })
    }

    fn encode_body<B: BufMut>(&self, buf: &mut B) -> Result<()> {
        self.visual.encode(buf)?;
        self.av1c.encode(buf)?;
        self.btrt.encode(buf)?;
        self.ccst.encode(buf)?;
        self.colr.encode(buf)?;
        if let Some(spatial) = &self.spatial {
            spatial.encode(buf)?;
        }
        self.pasp.encode(buf)?;
        self.taic.encode(buf)?;

        Ok(())
    }
}

// https://aomediacodec.github.io/av1-isobmff/#av1codecconfigurationbox-section
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Av1c {
    pub seq_profile: u8,
    pub seq_level_idx_0: u8,
    pub seq_tier_0: bool,
    pub high_bitdepth: bool,
    pub twelve_bit: bool,
    pub monochrome: bool,
    pub chroma_subsampling_x: bool,
    pub chroma_subsampling_y: bool,
    pub chroma_sample_position: u8, // 0..3
    pub initial_presentation_delay: Option<u8>,
    pub config_obus: Vec<u8>,
}

impl Atom for Av1c {
    const KIND: FourCC = FourCC::new(b"av1C");

    fn decode_body<B: Buf>(buf: &mut B) -> Result<Self> {
        let version = u8::decode(buf)?;
        if version != 0b1000_0001 {
            return Err(Error::UnknownVersion(version));
        }

        let v = u8::decode(buf)?;
        let seq_profile = v >> 5;
        let seq_level_idx_0 = v & 0b11111;

        let v = u8::decode(buf)?;
        let seq_tier_0 = (v >> 7) == 1;
        let high_bitdepth = ((v >> 6) & 0b1) == 1;
        let twelve_bit = ((v >> 5) & 0b1) == 1;
        let monochrome = ((v >> 4) & 0b1) == 1;
        let chroma_subsampling_x = ((v >> 3) & 0b1) == 1;
        let chroma_subsampling_y = ((v >> 2) & 0b1) == 1;
        let chroma_sample_position = v & 0b11;

        let v = u8::decode(buf)?;
        let reserved = v >> 5;
        if reserved != 0 {
            return Err(Error::Reserved);
        }

        let initial_presentation_delay_present = (v >> 4) & 0b1;
        let initial_presentation_delay_minus_one = v & 0b1111;

        let initial_presentation_delay = if initial_presentation_delay_present == 1 {
            Some(initial_presentation_delay_minus_one + 1)
        } else {
            if initial_presentation_delay_minus_one != 0 {
                return Err(Error::Reserved);
            }

            None
        };

        let config_obus = Vec::decode(buf)?;

        Ok(Self {
            seq_profile,
            seq_level_idx_0,
            seq_tier_0,
            high_bitdepth,
            twelve_bit,
            monochrome,
            chroma_subsampling_x,
            chroma_subsampling_y,
            chroma_sample_position,
            initial_presentation_delay,
            config_obus,
        })
    }

    fn encode_body<B: BufMut>(&self, buf: &mut B) -> Result<()> {
        if self.seq_profile > 0b111
            || self.seq_level_idx_0 > 0b1_1111
            || self.chroma_sample_position > 0b11
        {
            return Err(Error::InvalidSize);
        }

        let delay_byte = match self.initial_presentation_delay {
            Some(delay @ 1..=16) => (delay - 1) | 0b0001_0000,
            Some(_) => return Err(Error::InvalidSize),
            None => 0b0000_0000,
        };

        0b1000_0001_u8.encode(buf)?;
        ((self.seq_profile << 5) | self.seq_level_idx_0).encode(buf)?;

        (((self.seq_tier_0 as u8) << 7)
            | ((self.high_bitdepth as u8) << 6)
            | ((self.twelve_bit as u8) << 5)
            | ((self.monochrome as u8) << 4)
            | ((self.chroma_subsampling_x as u8) << 3)
            | ((self.chroma_subsampling_y as u8) << 2)
            | self.chroma_sample_position)
            .encode(buf)?;

        delay_byte.encode(buf)?;

        self.config_obus.encode(buf)?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_av1c_encode_rejects_zero_initial_presentation_delay() {
        let av1c = Av1c {
            initial_presentation_delay: Some(0),
            ..Default::default()
        };
        let mut buf = Vec::new();
        assert!(matches!(
            av1c.encode_body(&mut buf),
            Err(Error::InvalidSize)
        ));
    }

    #[test]
    fn test_av1c_encode_rejects_out_of_range_initial_presentation_delay() {
        let av1c = Av1c {
            initial_presentation_delay: Some(17),
            ..Default::default()
        };
        let mut buf = Vec::new();
        assert!(matches!(
            av1c.encode_body(&mut buf),
            Err(Error::InvalidSize)
        ));
    }

    #[test]
    fn test_av1c_encode_rejects_out_of_range_packed_fields() {
        let cases = [
            Av1c {
                seq_profile: 8,
                ..Default::default()
            },
            Av1c {
                seq_level_idx_0: 32,
                ..Default::default()
            },
            Av1c {
                chroma_sample_position: 4,
                ..Default::default()
            },
        ];

        for av1c in cases {
            let mut buf = Vec::new();
            assert!(
                matches!(av1c.encode_body(&mut buf), Err(Error::InvalidSize)),
                "expected InvalidSize for {av1c:?}"
            );
        }
    }

    #[test]
    fn test_av1c_encode_valid_boundary_values_roundtrip() {
        let av1c = Av1c {
            seq_profile: 7,
            seq_level_idx_0: 31,
            chroma_sample_position: 3,
            initial_presentation_delay: Some(16),
            ..Default::default()
        };
        let mut buf = Vec::new();
        av1c.encode_body(&mut buf).unwrap();
        let decoded = Av1c::decode_body(&mut buf.as_slice()).unwrap();
        assert_eq!(decoded, av1c);

        let av1c_min = Av1c {
            initial_presentation_delay: Some(1),
            ..Default::default()
        };
        let mut buf = Vec::new();
        av1c_min.encode_body(&mut buf).unwrap();
        let decoded = Av1c::decode_body(&mut buf.as_slice()).unwrap();
        assert_eq!(decoded, av1c_min);
    }
}
