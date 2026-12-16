mod covr;
mod cprt;
mod data;
mod desc;
mod name;
mod tool;
mod year;

pub use covr::*;
pub use cprt::*;
pub use data::*;
pub use desc::*;
pub use name::*;
pub use tool::*;
pub use year::*;

use crate::*;

/// Below this value, a child's raw fourcc looks like a big-endian 1-based
/// index (top byte zero) rather than 4 ASCII/Latin1 tag characters — the
/// scheme Apple's `mdta`-keyed metadata (see [`Keys`]) uses for `ilst` items.
const MDTA_INDEX_LIMIT: u32 = 0x0100_0000;

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Ilst {
    // Each item holds every value in file order. Writers normally store an
    // item once, but some repeat items, and readers such as FFmpeg accept
    // that, so nothing is dropped.
    pub name: Vec<Name>,
    pub year: Vec<Year>, // Called day in the spec
    pub covr: Vec<Covr>,
    pub desc: Vec<Desc>,
    pub ctoo: Vec<Tool>,      // 4CC: "©too"
    pub cprt: Vec<Copyright>, // iTunes item, NOT the ISO CopyrightBox

    /// Apple `mdta`-keyed items, keyed by their 1-based index into the
    /// sibling [`Keys`] box's entries.
    pub mdta: Vec<(u32, IlstData)>,
}

impl Atom for Ilst {
    const KIND: FourCC = FourCC::new(b"ilst");

    fn decode_body<B: Buf>(buf: &mut B) -> Result<Self> {
        let mut name = vec![];
        let mut year = vec![];
        let mut covr = vec![];
        let mut desc = vec![];
        let mut ctoo = vec![];
        let mut cprt = vec![];
        let mut mdta = vec![];

        // `ilst` children live in the iTunes metadata namespace, which reuses
        // fourccs of unrelated ISO atoms — an ilst `cprt` item wraps a `data`
        // atom while the ISO CopyrightBox is a FullBox with a language code.
        // Dispatch by header against the ilst namespace only, never through
        // the global `Any` table.
        while let Some(header) = Header::decode_maybe(buf)? {
            let size = header.size.unwrap_or(buf.remaining());
            if size > buf.remaining() {
                // Truncated child: stop and let the caller's remaining-bytes
                // check report it, matching `Any::decode_maybe`.
                break;
            }
            match header.kind {
                Name::KIND => name.push(Name::decode_atom(&header, buf)?),
                Year::KIND => year.push(Year::decode_atom(&header, buf)?),
                Covr::KIND => covr.push(Covr::decode_atom(&header, buf)?),
                Desc::KIND => desc.push(Desc::decode_atom(&header, buf)?),
                Tool::KIND => ctoo.push(Tool::decode_atom(&header, buf)?),
                Copyright::KIND => cprt.push(Copyright::decode_atom(&header, buf)?),
                kind => {
                    let index = u32::from(kind);

                    let mdta_item = if index < MDTA_INDEX_LIMIT {
                        IlstData::decode(&mut buf.slice(size)).ok()
                    } else {
                        None
                    };

                    if let Some(data) = mdta_item {
                        mdta.push((index, data))
                    } else {
                        let body = Vec::decode(&mut buf.slice(size))?;
                        Self::decode_unknown(&Any::Unknown(kind, body))?;
                    }

                    buf.advance(size);
                }
            }
        }

        Ok(Ilst {
            name,
            year,
            covr,
            desc,
            ctoo,
            cprt,
            mdta,
        })
    }

    fn encode_body<B: BufMut>(&self, buf: &mut B) -> Result<()> {
        self.name.encode(buf)?;
        self.year.encode(buf)?;
        self.covr.encode(buf)?;
        self.desc.encode(buf)?;
        self.ctoo.encode(buf)?;
        self.cprt.encode(buf)?;

        for (index, data) in &self.mdta {
            if *index == 0 || *index >= MDTA_INDEX_LIMIT {
                // A top-byte-nonzero index would encode as a FourCC that
                // looks like (or collides with) a real ASCII/Latin1 tag,
                // silently changing meaning on the next decode.
                return Err(Error::Unsupported("mdta index out of range"));
            }

            buf.encode_atom(*index, |buf| data.encode(buf))?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ilst() {
        let expected = Ilst {
            year: vec![Year("src_year".to_string())],
            ..Default::default()
        };

        let mut buf = Vec::new();
        expected.encode(&mut buf).unwrap();

        let mut buf = buf.as_ref();
        let decoded = Ilst::decode(&mut buf).unwrap();
        assert_eq!(decoded, expected);
    }

    #[test]
    fn test_ilst_empty() {
        let expected = Ilst::default();
        let mut buf = Vec::new();
        expected.encode(&mut buf).unwrap();

        let mut buf = buf.as_ref();
        let decoded = Ilst::decode(&mut buf).unwrap();
        assert_eq!(decoded, expected);
    }

    // Build `[size:u32][fourcc][body]`.
    fn atom_box(fourcc: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = Vec::with_capacity(8 + body.len());
        v.extend_from_slice(&((8 + body.len()) as u32).to_be_bytes());
        v.extend_from_slice(fourcc);
        v.extend_from_slice(body);
        v
    }

    // An iTunes `cprt` item (as written by FFmpeg for `-metadata copyright`)
    // wraps a `data` atom. Pre-fix, Ilst dispatched it through the global
    // `Any` table where the fourcc collides with the ISO CopyrightBox, so the
    // whole decode failed with UnderDecode(cprt).
    #[test]
    fn test_ilst_itunes_cprt() {
        let text = b"(c) 2026 Example";
        let mut data_body = Vec::new();
        data_body.extend_from_slice(&1u32.to_be_bytes()); // type indicator: UTF-8
        data_body.extend_from_slice(&0u32.to_be_bytes()); // country + language
        data_body.extend_from_slice(text);
        let cprt_item = atom_box(b"cprt", &atom_box(b"data", &data_body));
        let encoded = atom_box(b"ilst", &cprt_item);

        let decoded = Ilst::decode(&mut encoded.as_slice()).unwrap();
        assert_eq!(
            decoded,
            Ilst {
                cprt: vec![Copyright {
                    country_indicator: 0,
                    language_indicator: 0,
                    text: "(c) 2026 Example".into(),
                }],
                ..Default::default()
            }
        );

        // The encoder writes the same long-style `data` layout back.
        let mut reencoded = Vec::new();
        decoded.encode(&mut reencoded).unwrap();
        assert_eq!(reencoded, encoded);
    }

    // An `ilst` with every known item set to each of `texts`, in order.
    fn all_items(texts: &[&str]) -> Ilst {
        let text = |text: &&str| (*text).to_string();
        Ilst {
            name: texts.iter().map(|t| Name(text(t))).collect(),
            year: texts.iter().map(|t| Year(text(t))).collect(),
            covr: texts.iter().map(|t| Covr(text(t).into_bytes())).collect(),
            desc: texts
                .iter()
                .map(|t| Desc {
                    country_indicator: 0,
                    language_indicator: 0,
                    text: text(t),
                })
                .collect(),
            ctoo: texts
                .iter()
                .map(|t| Tool {
                    country_indicator: 0,
                    language_indicator: 0,
                    text: text(t),
                })
                .collect(),
            cprt: texts
                .iter()
                .map(|t| Copyright {
                    country_indicator: 0,
                    language_indicator: 0,
                    text: text(t),
                })
                .collect(),
            mdta: vec![],
        }
    }

    // Encode an `ilst` holding every known item twice, first with the items
    // of `all_items(&["first"])`, then with those of `all_items(&["second"])`.
    fn repeated_items() -> Vec<u8> {
        let mut body = Vec::new();
        for text in ["first", "second"] {
            let mut encoded = Vec::new();
            all_items(&[text]).encode(&mut encoded).unwrap();
            body.extend_from_slice(&encoded[8..]);
        }
        atom_box(b"ilst", &body)
    }

    // A single value per item decodes to a one-element list and encodes back
    // to the same bytes.
    #[test]
    fn test_ilst_single_items() {
        let expected = all_items(&["only"]);
        let mut encoded = Vec::new();
        expected.encode(&mut encoded).unwrap();

        let decoded = Ilst::decode(&mut encoded.as_slice()).unwrap();
        assert_eq!(decoded, expected);
        assert_eq!(decoded.name, vec![Name("only".into())]);
    }

    // Some writers repeat items, and players accept such files. Every value
    // is kept, in file order.
    #[test]
    fn test_ilst_repeated_items_keep_all() {
        let encoded = repeated_items();
        let decoded = Ilst::decode(&mut encoded.as_slice()).unwrap();
        assert_eq!(decoded, all_items(&["first", "second"]));
    }

    // Repeated items encode back in the order they were decoded, so a
    // decode/encode/decode cycle yields the same values.
    #[test]
    fn test_ilst_repeated_items_round_trip() {
        let expected = all_items(&["first", "second"]);
        let mut encoded = Vec::new();
        expected.encode(&mut encoded).unwrap();

        let decoded = Ilst::decode(&mut encoded.as_slice()).unwrap();
        assert_eq!(decoded, expected);

        let mut reencoded = Vec::new();
        decoded.encode(&mut reencoded).unwrap();
        assert_eq!(reencoded, encoded);
    }

    // Unknown ilst items still go through decode_unknown (an error in
    // strict/test builds, a warning otherwise).
    #[test]
    fn test_ilst_unknown_item() {
        let mut data_body = Vec::new();
        data_body.extend_from_slice(&1u32.to_be_bytes());
        data_body.extend_from_slice(&0u32.to_be_bytes());
        data_body.extend_from_slice(b"Some Artist");
        let art_item = atom_box(b"\xa9ART", &atom_box(b"data", &data_body));
        let encoded = atom_box(b"ilst", &art_item);

        let result = Ilst::decode(&mut encoded.as_slice());
        match result {
            Err(Error::UnexpectedBox(kind)) => assert_eq!(kind, FourCC::new(b"\xa9ART")),
            other => panic!("expected UnexpectedBox, got {other:?}"),
        }
    }

    // Apple's `mdta`-keyed metadata scheme (used alongside a sibling `keys`
    // box) keys each `ilst` item by a raw 1-based index rather than a
    // well-known fourcc — the index is stored where a fourcc would be, with
    // its top byte zero (so it can't collide with a real ASCII/Latin1 tag).
    #[test]
    fn test_ilst_mdta_item() {
        let mut data_body = Vec::new();
        data_body.extend_from_slice(&1u32.to_be_bytes()); // type indicator: UTF-8
        data_body.extend_from_slice(&0u32.to_be_bytes()); // country + language
        data_body.extend_from_slice(b"Apple");
        let item = atom_box(&1u32.to_be_bytes(), &atom_box(b"data", &data_body));
        let encoded = atom_box(b"ilst", &item);

        let decoded = Ilst::decode(&mut encoded.as_slice()).unwrap();
        assert_eq!(
            decoded,
            Ilst {
                mdta: vec![(
                    1,
                    IlstData {
                        country_indicator: 0,
                        language_indicator: 0,
                        value: IlstDataValue::Utf8("Apple".into()),
                    }
                )],
                ..Default::default()
            }
        );

        // The encoder writes the same long-style `data` layout back.
        let mut reencoded = Vec::new();
        decoded.encode(&mut reencoded).unwrap();
        assert_eq!(reencoded, encoded);
    }

    // An out-of-range index would encode as a FourCC whose top byte is
    // nonzero, which could look like (or collide with) a real ASCII/Latin1
    // tag on the next decode -- reject it instead of silently corrupting it.
    #[test]
    fn test_ilst_mdta_index_out_of_range_rejected() {
        let ilst = Ilst {
            mdta: vec![(
                MDTA_INDEX_LIMIT,
                IlstData {
                    country_indicator: 0,
                    language_indicator: 0,
                    value: IlstDataValue::Utf8("Apple".into()),
                },
            )],
            ..Default::default()
        };

        let mut buf = Vec::new();
        let err = ilst.encode(&mut buf).unwrap_err();
        assert!(matches!(err, Error::Unsupported(_)));
    }
}
