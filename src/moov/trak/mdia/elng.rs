use crate::*;

/// ExtendedLanguageBox (ISO/IEC 14496-12 §8.4.6): the track's BCP-47 language tag, which
/// supersedes `mdhd.language` when present.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Elng {
    pub extended_language: String,
}

impl AtomExt for Elng {
    type Ext = ();
    const KIND_EXT: FourCC = FourCC::new(b"elng");

    fn decode_body_ext<B: Buf>(buf: &mut B, _ext: ()) -> Result<Self> {
        let extended_language = String::decode(buf)?;
        Ok(Elng { extended_language })
    }

    fn encode_body_ext<B: BufMut>(&self, buf: &mut B) -> Result<()> {
        self.extended_language.as_str().encode(buf)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENCODED: &[u8] = &[
        0x00, 0x00, 0x00, 0x12, b'e', b'l', b'n', b'g', 0x00, 0x00, 0x00, 0x00, b'e', b'n', b'-',
        b'U', b'S', 0,
    ];

    #[test]
    fn test_elng() {
        let elng = Elng {
            extended_language: "en-US".into(),
        };

        let mut buf = Vec::new();
        elng.encode(&mut buf).unwrap();
        assert_eq!(buf.as_slice(), ENCODED);

        let decoded = Elng::decode(&mut std::io::Cursor::new(ENCODED)).unwrap();
        assert_eq!(decoded, elng);
    }

    #[test]
    fn test_mdia_elng() {
        let mdia = Mdia {
            mdhd: Mdhd {
                language: "por".into(),
                ..Default::default()
            },
            elng: Some(Elng {
                extended_language: "pt-BR".into(),
            }),
            ..Default::default()
        };

        let mut buf = Vec::new();
        mdia.encode(&mut buf).unwrap();

        let decoded = Mdia::decode(&mut buf.as_slice()).unwrap();
        assert_eq!(decoded, mdia);
    }
}
