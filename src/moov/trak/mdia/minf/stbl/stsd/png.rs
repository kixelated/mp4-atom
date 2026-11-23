use crate::*;

/// PNG ('png '), QuickTime's PNG visual sample entry, where every sample is a
/// complete PNG image.
///
/// Like [`Jpeg`], PNG has no separate decoder configuration box: each sample
/// is a self-contained PNG datastream (per the
/// [PNG specification](https://www.w3.org/TR/png-3/) | ISO/IEC 15948), so this
/// is just a [`Visual`] sample entry plus the usual optional extension boxes.
///
/// `'png '` itself is a QuickTime-registered codec, not part of the ISO base
/// media file format -- see its
/// [MP4RA registration](https://mp4ra.org/registered-types/codecs) (spec:
/// "QT").
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Png {
    pub visual: Visual,
    pub btrt: Option<Btrt>,
    pub colr: Vec<Colr>,
    pub pasp: Option<Pasp>,
    pub fiel: Option<Fiel>,
    pub spatial: Option<Box<Spatial>>,
}

impl Atom for Png {
    const KIND: FourCC = FourCC::new(b"png ");

    fn decode_body<B: Buf>(buf: &mut B) -> Result<Self> {
        let visual = Visual::decode(buf)?;

        let mut btrt = None;
        let mut colr = Vec::new();
        let mut pasp = None;
        let mut fiel = None;
        let mut spatial = None;
        while let Some(atom) = Any::decode_maybe(buf)? {
            match atom {
                Any::Btrt(atom) => btrt.insert_once(atom)?,
                Any::Colr(atom) => colr.push(atom),
                Any::Pasp(atom) => pasp.insert_once(atom)?,
                Any::Fiel(atom) => fiel.insert_once(atom)?,
                atom => Spatial::decode_child::<Self>(&mut spatial, atom)?,
            }
        }
        skip_trailing_padding(buf);

        Ok(Self {
            visual,
            btrt,
            colr,
            pasp,
            fiel,
            spatial,
        })
    }

    fn encode_body<B: BufMut>(&self, buf: &mut B) -> Result<()> {
        self.visual.encode(buf)?;
        self.btrt.encode(buf)?;
        self.colr.encode(buf)?;
        if let Some(spatial) = &self.spatial {
            spatial.encode(buf)?;
        }
        self.pasp.encode(buf)?;
        self.fiel.encode(buf)?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_png_roundtrip() {
        let expected = Png {
            visual: Visual {
                data_reference_index: 1,
                width: 1920,
                height: 1080,
                compressor: "PNG".into(),
                ..Default::default()
            },
            btrt: Some(Btrt {
                buffer_size_db: 0,
                max_bitrate: 5_000_000,
                avg_bitrate: 2_000_000,
            }),
            colr: Vec::new(),
            pasp: Some(Pasp {
                h_spacing: 1,
                v_spacing: 1,
            }),
            fiel: None,
            spatial: Default::default(),
        };

        let mut buf = Vec::new();
        expected.encode(&mut buf).unwrap();
        assert_eq!(&buf[4..8], b"png ");

        let decoded = Png::decode(&mut buf.as_slice()).expect("failed to decode png");
        assert_eq!(decoded, expected);
    }

    #[test]
    fn test_png_minimal() {
        // No optional boxes at all -- just the bare VisualSampleEntry.
        let expected = Png {
            visual: Visual {
                data_reference_index: 1,
                width: 640,
                height: 480,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut buf = Vec::new();
        expected.encode(&mut buf).unwrap();

        let decoded = Png::decode(&mut buf.as_slice()).expect("failed to decode png");
        assert_eq!(decoded, expected);
    }
}
