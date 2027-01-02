use crate::*;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct QuicktimeLocation {
    pub language: String,
    pub location: String,
}

impl Atom for QuicktimeLocation {
    const KIND: FourCC = FourCC::new(&[0xA9, 0x78, 0x79, 0x7A]);

    fn decode_body<B: Buf>(buf: &mut B) -> Result<Self> {
        let length = u16::decode(buf)?;
        let language_code = u16::decode(buf)?;
        let language = language_string(language_code);
        let location = decode_utf8_string_with_length(buf, length as usize)?;
        skip_trailing_padding(buf);
        Ok(QuicktimeLocation { language, location })
    }

    fn encode_body<B: BufMut>(&self, buf: &mut B) -> Result<()> {
        // temp hack
        let length: u16 = self
            .location
            .len()
            .try_into()
            .map_err(|_| Error::TooLarge(Self::KIND))?;
        length.encode(buf)?;
        let language_code = language_code(&self.language);
        language_code.encode(buf)?;
        buf.append_slice(self.location.as_bytes());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENCODED_LOCATION: &[u8] = &[
        0x00, 0x00, 0x00, 0x1e, 0xa9, 0x78, 0x79, 0x7a, 0x00, 0x12, 0x15, 0xc7, 0x2d, 0x33, 0x31,
        0x2e, 0x35, 0x30, 0x38, 0x38, 0x2b, 0x31, 0x33, 0x38, 0x2e, 0x35, 0x36, 0x39, 0x38, 0x2f,
    ];

    #[test]
    fn test_location_decode() {
        let expected = QuicktimeLocation {
            language: "eng".into(),
            location: "-31.5088+138.5698/".into(),
        };

        let buf: &mut std::io::Cursor<&&[u8]> = &mut std::io::Cursor::new(&ENCODED_LOCATION);
        let decoded = QuicktimeLocation::decode(buf).expect("failed to decode quicktime location");
        assert_eq!(decoded, expected);
    }

    #[test]
    fn test_location_encode() {
        let location = QuicktimeLocation {
            language: "eng".into(),
            location: "-31.5088+138.5698/".into(),
        };
        let mut buf = Vec::new();
        location.encode(&mut buf).unwrap();
        assert_eq!(buf, ENCODED_LOCATION);
    }
}
