//! Binary, uncompressed 3D MetaImages with one channel and inline voxel data.

use std::{collections::HashMap, fmt, fs, io, path::Path, str::FromStr};

use crate::{Geometry, Volume};

pub struct Mha {
    /// Stored samples converted to f32, without intensity rescaling.
    pub volume: Volume<f32>,
    pub element_type: ElementType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElementType {
    Short,
    UShort,
    UChar,
    Float,
}

impl fmt::Display for ElementType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Short => "MET_SHORT",
            Self::UShort => "MET_USHORT",
            Self::UChar => "MET_UCHAR",
            Self::Float => "MET_FLOAT",
        })
    }
}

#[derive(Debug, thiserror::Error)]
pub enum MhaError {
    #[error("cannot read MetaImage: {0}")]
    Io(#[from] io::Error),
    #[error("invalid MetaImage header: {0}")]
    Invalid(&'static str),
    #[error("unsupported MetaImage: {0}")]
    Unsupported(&'static str),
    #[error("MetaImage size overflows")]
    Overflow,
    #[error("expected {expected} voxel bytes, found {actual}")]
    DataLength { expected: usize, actual: usize },
    #[error("cannot allocate MetaImage samples")]
    Allocation(#[from] std::collections::TryReserveError),
    #[error("invalid MetaImage volume: {0}")]
    Volume(#[from] crate::Error),
}

pub fn read_mha(path: impl AsRef<Path>) -> Result<Mha, MhaError> {
    parse_mha(&fs::read(path)?)
}

type Fields<'a> = HashMap<&'a str, &'a str>;

fn split_header(mut bytes: &[u8]) -> Result<(Fields<'_>, &[u8]), MhaError> {
    let mut fields = Fields::new();
    // Stop exactly after LOCAL's LF. Even a space, CR or LF can be a voxel byte.
    while let Some(end) = bytes.iter().position(|&b| b == b'\n') {
        let line = str::from_utf8(&bytes[..end])
            .map_err(|_| MhaError::Invalid("header encoding"))?
            .trim();
        bytes = &bytes[end + 1..];
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or(MhaError::Invalid("expected key = value"))?;
        let value = value.trim();
        let key = match key.trim() {
            "ElementDataFile" if value == "LOCAL" => return Ok((fields, bytes)),
            "ElementDataFile" => {
                return Err(MhaError::Unsupported("expected ElementDataFile = LOCAL"));
            }
            "ElementByteOrderMSB" => "BinaryDataByteOrderMSB",
            "Position" | "Origin" => "Offset",
            "Orientation" | "Rotation" => "TransformMatrix",
            "ElementOrigin" | "ElementDirection" => {
                return Err(MhaError::Unsupported("versioned image geometry"));
            }
            "" => return Err(MhaError::Invalid("empty key")),
            key @ ("NDims"
            | "DimSize"
            | "ObjectType"
            | "FileFormatVersion"
            | "HeaderSize"
            | "ElementType"
            | "ElementNumberOfChannels"
            | "BinaryData"
            | "CompressedData"
            | "BinaryDataByteOrderMSB"
            | "Offset"
            | "DistanceUnits"
            | "ElementSize"
            | "ElementSpacing"
            | "TransformMatrix") => key,
            _ => continue,
        };
        if fields.insert(key, value).is_some() {
            return Err(MhaError::Invalid("duplicate field or alias"));
        }
    }
    Err(MhaError::Invalid(
        "missing ElementDataFile or final newline",
    ))
}

fn flag(fields: &Fields<'_>, key: &'static str, default: bool) -> Result<bool, MhaError> {
    match fields.get(key).copied() {
        None => Ok(default),
        Some(v) if v == "1" || v.eq_ignore_ascii_case("true") => Ok(true),
        Some(v) if v == "0" || v.eq_ignore_ascii_case("false") => Ok(false),
        _ => Err(MhaError::Invalid(key)),
    }
}

fn numbers<T: FromStr, const N: usize>(
    fields: &Fields<'_>,
    key: &'static str,
    mut values: [T; N],
) -> Result<[T; N], MhaError> {
    let Some(text) = fields.get(key) else {
        return Ok(values);
    };
    let mut parts = text.split_ascii_whitespace();
    for value in &mut values {
        let part = parts.next().ok_or(MhaError::Invalid(key))?;
        *value = part.parse().map_err(|_| MhaError::Invalid(key))?;
    }
    if parts.next().is_some() {
        return Err(MhaError::Invalid(key));
    }
    Ok(values)
}

fn geometry(fields: &Fields<'_>) -> Result<Geometry, MhaError> {
    let origin = numbers(fields, "Offset", [0.; 3])?;
    let size = numbers(fields, "ElementSize", [1.; 3])?;
    let spacing = numbers(fields, "ElementSpacing", size)?;
    // ITK MetaImageIO: each consecutive triple is one index axis in physical space.
    let identity = [1., 0., 0., 0., 1., 0., 0., 0., 1.];
    let [a, b, c, d, e, f, g, h, i] = numbers(fields, "TransformMatrix", identity)?;
    Ok(Geometry::new(
        origin,
        spacing,
        [[a, b, c], [d, e, f], [g, h, i]],
    )?)
}

pub fn parse_mha(bytes: &[u8]) -> Result<Mha, MhaError> {
    let (fields, raw) = split_header(bytes)?;
    for (key, required) in [
        ("ObjectType", "Image"),
        ("FileFormatVersion", "0"),
        ("HeaderSize", "0"),
        ("ElementNumberOfChannels", "1"),
        ("DistanceUnits", "mm"),
    ] {
        if fields.get(key).is_some_and(|&v| v != required) {
            return Err(MhaError::Unsupported(key));
        }
    }
    match fields.get("NDims").copied() {
        None => return Err(MhaError::Invalid("missing NDims")),
        Some("3") => (),
        Some(_) => return Err(MhaError::Unsupported("expected NDims = 3")),
    }
    if !flag(&fields, "BinaryData", true)? {
        return Err(MhaError::Unsupported("ASCII data"));
    }
    if flag(&fields, "CompressedData", false)? {
        return Err(MhaError::Unsupported("compressed data"));
    }
    let msb = flag(
        &fields,
        "BinaryDataByteOrderMSB",
        cfg!(target_endian = "big"),
    )?;
    let element_type = match fields.get("ElementType").copied() {
        Some("MET_SHORT") => ElementType::Short,
        Some("MET_USHORT") => ElementType::UShort,
        Some("MET_UCHAR") => ElementType::UChar,
        Some("MET_FLOAT") => ElementType::Float,
        Some(_) => return Err(MhaError::Unsupported("ElementType")),
        None => return Err(MhaError::Invalid("missing ElementType")),
    };
    let dims = numbers(&fields, "DimSize", [0usize; 3])?;
    if dims.contains(&0) {
        return Err(MhaError::Invalid("DimSize"));
    }
    let count = dims
        .into_iter()
        .try_fold(1usize, usize::checked_mul)
        .ok_or(MhaError::Overflow)?;
    let geometry = geometry(&fields)?;
    let data = match (element_type, msb) {
        (ElementType::UChar, _) => decode(raw, count, u8::from_le_bytes),
        (ElementType::Short, false) => decode(raw, count, i16::from_le_bytes),
        (ElementType::Short, true) => decode(raw, count, i16::from_be_bytes),
        (ElementType::UShort, false) => decode(raw, count, u16::from_le_bytes),
        (ElementType::UShort, true) => decode(raw, count, u16::from_be_bytes),
        (ElementType::Float, false) => decode(raw, count, f32::from_le_bytes),
        (ElementType::Float, true) => decode(raw, count, f32::from_be_bytes),
    }?;
    Ok(Mha {
        volume: Volume::new(dims, geometry, data)?,
        element_type,
    })
}

fn decode<T: Into<f32>, const N: usize>(
    raw: &[u8],
    count: usize,
    read: impl Fn([u8; N]) -> T,
) -> Result<Vec<f32>, MhaError> {
    let expected = count.checked_mul(N).ok_or(MhaError::Overflow)?;
    if raw.len() != expected {
        return Err(MhaError::DataLength {
            expected,
            actual: raw.len(),
        });
    }
    let mut data = Vec::new();
    data.try_reserve_exact(count)?;
    let (samples, _) = raw.as_chunks::<N>();
    data.extend(samples.iter().map(|&sample| read(sample).into()));
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_signed_samples_and_index_axis_directions() -> Result<(), MhaError> {
        let bytes = b"ObjectType = Image\r\nNDims = 3\r\n\
            BinaryData = True\r\nBinaryDataByteOrderMSB = False\r\n\
            DimSize = 2 2 2\r\nElementType = MET_SHORT\r\n\
            DistanceUnits = mm\r\nElementSize = 1 1 1\r\n\
            Offset = 10 20 30\r\nElementSpacing = 2 3 5\r\n\
            TransformMatrix = 0 1 0 -1 0 0 0 0 1\r\n\
            ElementDataFile = LOCAL\r\n\
            \x00\xfc\x01\x00\x02\x00\x03\x00\x04\x00\x05\x00\x06\x00\xff\x7f";
        let Mha {
            volume,
            element_type,
        } = parse_mha(bytes)?;
        assert_eq!(element_type, ElementType::Short);
        assert_eq!(volume.dims(), [2, 2, 2]);
        assert_eq!(volume.data(), &[-1024., 1., 2., 3., 4., 5., 6., 32767.]);
        assert_eq!(volume.get([0, 1, 1]), Some(&6.));
        let g = volume.geometry();
        // One step along i, j, k moves +2Y, -3X, +5Z respectively.
        assert_eq!(g.physical([1., 0., 0.]), [10., 22., 30.]);
        assert_eq!(g.physical([0., 1., 0.]), [7., 20., 30.]);
        assert_eq!(g.physical([0., 0., 1.]), [10., 20., 35.]);
        Ok(())
    }

    #[test]
    fn preserves_initial_whitespace_bytes_and_defaults() -> Result<(), MhaError> {
        let image = parse_mha(
            b"NDims=3\nDimSize=3 1 1\nElementType=MET_UCHAR\nElementDataFile=LOCAL\n\n\r ",
        )?;
        assert_eq!(image.element_type, ElementType::UChar);
        assert_eq!(image.volume.data(), &[10., 13., 32.]);
        assert_eq!(image.volume.geometry().physical([1., 2., 3.]), [1., 2., 3.]);
        Ok(())
    }

    #[test]
    fn reads_big_endian_samples_and_spacing_fallback() -> Result<(), MhaError> {
        let image = parse_mha(b"NDims=3\nDimSize=1 1 1\nElementType=MET_USHORT\n\
            ElementByteOrderMSB=True\nPosition=4 5 6\nElementSize=2 2 3\nElementDataFile=LOCAL\n\xff\x01")?;
        assert_eq!(image.element_type, ElementType::UShort);
        assert_eq!(image.volume.data(), &[65281.]);
        assert_eq!(image.volume.geometry().physical([1., 1., 1.]), [6., 7., 9.]);
        let image = parse_mha(
            b"NDims=3\nDimSize=1 1 1\nElementType=MET_FLOAT\n\
            BinaryDataByteOrderMSB=True\nElementDataFile=LOCAL\n\xbf\xc0\x00\x00",
        )?;
        assert_eq!(image.element_type, ElementType::Float);
        assert_eq!(image.volume.data(), &[-1.5]);
        Ok(())
    }

    fn with_header(fields: &str) -> Result<Mha, MhaError> {
        let input = format!(
            "NDims=3\nDimSize=1 1 1\nElementType=MET_UCHAR\n{fields}\nElementDataFile=LOCAL\nX"
        );
        parse_mha(input.as_bytes())
    }

    #[test]
    fn rejects_unsupported_layouts_before_decoding() {
        for field in [
            "BinaryData=False",
            "CompressedData=True",
            "ElementNumberOfChannels=2",
            "DistanceUnits=cm",
            "HeaderSize=-1",
            "ElementDataFile=external.raw",
            "ElementDataFile=LIST",
        ] {
            assert!(matches!(with_header(field), Err(MhaError::Unsupported(_))));
        }
    }

    #[test]
    fn rejects_ambiguous_or_invalid_geometry() {
        assert!(matches!(
            with_header("Offset=0 0 0\nOrigin=1 2 3"),
            Err(MhaError::Invalid(_))
        ));
        assert!(matches!(
            with_header("ElementSpacing=1 NaN 1"),
            Err(MhaError::Volume(_))
        ));
    }

    #[test]
    fn distinguishes_bad_dimensions_overflow_and_wrong_length() {
        let parse = |dims: &str| {
            let input = format!(
                "NDims=3\nDimSize={dims}\nElementType=MET_SHORT\nElementDataFile=LOCAL\nXYZ"
            );
            parse_mha(input.as_bytes())
        };
        for dims in ["1 2", "1 2 3 4", "0 1 2", "1 -2 3"] {
            assert!(matches!(parse(dims), Err(MhaError::Invalid("DimSize"))));
        }
        for dims in [format!("{} 2 1", usize::MAX), format!("{} 1 1", usize::MAX)] {
            assert!(matches!(parse(&dims), Err(MhaError::Overflow)));
        }
        assert!(matches!(
            parse("2 1 1"),
            Err(MhaError::DataLength {
                expected: 4,
                actual: 3
            })
        ));
        assert!(matches!(
            parse("1 1 1"),
            Err(MhaError::DataLength {
                expected: 2,
                actual: 3
            })
        ));
    }
}
