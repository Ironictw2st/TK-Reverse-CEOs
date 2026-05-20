//! Minimal subset of `rpfm_lib::binary::{ReadBytes, WriteBytes}` —
//! only the methods ESF read/write paths actually call. Derived from
//! RPFM (MIT). See `LICENSE-RPFM.md`.
//!
//! Stripped (compared to upstream):
//! - All `read_vector_*` / `write_vector_*` (nalgebra dep)
//! - All `read_f16` / `write_f16` (half dep)
//! - `read_string_u8_0terminated` (memchr dep)
//! - `read_string_u16_0terminated` (itertools dep)
//! - `read_string_u8_iso_8859_15` / `write_string_u8_iso_8859_1` (unused)
//! - `read_string_colour_rgb` (unused)
//! - All `read_optional_*` / `write_optional_*` and `read_string_u8_0padded`
//!   variants — ESF doesn't use them.

use byteorder::{LittleEndian, ReadBytesExt, WriteBytesExt};
use encoding_rs::{ISO_8859_15, UTF_16LE};

use std::io::{Read, Seek, SeekFrom, Write};

use super::error::{RLibError, Result};

//---------------------------------------------------------------------------//
//                                ReadBytes
//---------------------------------------------------------------------------//

pub trait ReadBytes: Read + Seek {

    /// Returns the total length (in bytes) of the underlying stream.
    fn len(&mut self) -> Result<u64> {
        let old_pos = self.stream_position()?;
        let len = self.seek(SeekFrom::End(0))?;
        if old_pos != len {
            self.seek(SeekFrom::Start(old_pos))?;
        }
        Ok(len)
    }

    /// Read `size` bytes into a `Vec<u8>`. If `rewind`, restore the
    /// cursor position to where it was before the read.
    fn read_slice(&mut self, size: usize, rewind: bool) -> Result<Vec<u8>> {
        let mut data = vec![0; size];
        if size == 0 { return Ok(data); }
        self.read_exact(&mut data)?;
        if rewind {
            self.seek(SeekFrom::Current(-(size as i64)))?;
        }
        Ok(data)
    }

    fn read_bool(&mut self) -> Result<bool> {
        let value = self.read_u8()?;
        match value {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(RLibError::DecodingBoolError(value)),
        }
    }

    fn read_u8(&mut self)  -> Result<u8>  { ReadBytesExt::read_u8 (self).map_err(From::from) }
    fn read_u16(&mut self) -> Result<u16> { ReadBytesExt::read_u16::<LittleEndian>(self).map_err(From::from) }
    fn read_u24(&mut self) -> Result<u32> { ReadBytesExt::read_u24::<LittleEndian>(self).map_err(From::from) }
    fn read_u32(&mut self) -> Result<u32> { ReadBytesExt::read_u32::<LittleEndian>(self).map_err(From::from) }
    fn read_u64(&mut self) -> Result<u64> { ReadBytesExt::read_u64::<LittleEndian>(self).map_err(From::from) }
    fn read_i8(&mut self)  -> Result<i8>  { ReadBytesExt::read_i8 (self).map_err(From::from) }
    fn read_i16(&mut self) -> Result<i16> { ReadBytesExt::read_i16::<LittleEndian>(self).map_err(From::from) }
    fn read_i24(&mut self) -> Result<i32> { ReadBytesExt::read_i24::<LittleEndian>(self).map_err(From::from) }
    fn read_i32(&mut self) -> Result<i32> { ReadBytesExt::read_i32::<LittleEndian>(self).map_err(From::from) }
    fn read_i64(&mut self) -> Result<i64> { ReadBytesExt::read_i64::<LittleEndian>(self).map_err(From::from) }
    fn read_f32(&mut self) -> Result<f32> { ReadBytesExt::read_f32::<LittleEndian>(self).map_err(From::from) }
    fn read_f64(&mut self) -> Result<f64> { ReadBytesExt::read_f64::<LittleEndian>(self).map_err(From::from) }

    /// CA's variant of ULEB-128 — most-significant byte first, top bit
    /// set on all but the final byte. Length-prefix encoding used
    /// throughout the ESF body.
    fn read_cauleb128(&mut self) -> Result<u32> {
        let mut value: u32 = 0;
        let mut byte = self.read_u8()?;
        while (byte & 0x80) != 0 {
            value = (value << 7) | (byte & 0x7f) as u32;
            byte = self.read_u8()?;
        }
        value = (value << 7) | (byte & 0x7f) as u32;
        Ok(value)
    }

    /// Read `size` raw bytes and decode them as ISO-8859-15.
    ///
    /// The .ccd's "UTF-8" string table is mis-named in upstream's
    /// docstrings — it actually stores ISO-8859-15 (Latin-9), as
    /// proven by historical-figure names like `lü` containing `0xfc`
    /// (the Latin-1/15 code point for `ü`), which is invalid UTF-8.
    /// ISO-8859-15 maps every possible byte 0x00..0xff to exactly one
    /// Unicode code point, so this never fails and is lossless for
    /// the byte values the .ccd actually uses.
    ///
    /// Pure-ASCII strings are a subset of ISO-8859-15 and decode
    /// identically to UTF-8 — no change for the 99% case.
    fn read_string_u8(&mut self, size: usize) -> Result<String> {
        let mut data = vec![0; size];
        self.read_exact(&mut data)?;
        Ok(ISO_8859_15.decode(&data).0.to_string())
    }

    fn read_string_u16(&mut self, size: usize) -> Result<String> {
        let mut data = vec![0; size];
        self.read_exact(&mut data)?;
        Ok(UTF_16LE.decode(&data).0.to_string())
    }

    /// UTF-8 string with `u16` size prefix.
    fn read_sized_string_u8(&mut self) -> Result<String> {
        let size = self.read_u16()
            .map_err(|_| RLibError::DecodingStringSizeError("UTF-8 String".into()))?;
        self.read_string_u8(size as usize)
    }

    /// UTF-8 string with `u32` size prefix (CBAB variant).
    fn read_sized_string_u8_u32(&mut self) -> Result<String> {
        let size = self.read_u32()
            .map_err(|_| RLibError::DecodingStringSizeError("UTF-8 String".into()))?;
        self.read_string_u8(size as usize)
    }

    /// UTF-16 string. `u16` prefix = count of UTF-16 code units
    /// (NOT bytes).
    fn read_sized_string_u16(&mut self) -> Result<String> {
        let size = self.read_u16()
            .map_err(|_| RLibError::DecodingStringSizeError("UTF-16 String".into()))?;
        self.read_string_u16(size.wrapping_mul(2) as usize)
    }

    fn read_sized_string_u16_u32(&mut self) -> Result<String> {
        let size = self.read_u32()
            .map_err(|_| RLibError::DecodingStringSizeError("UTF-16 String".into()))?;
        self.read_string_u16(size.wrapping_mul(2) as usize)
    }
}

impl<R: Read + Seek> ReadBytes for R {}

//---------------------------------------------------------------------------//
//                                WriteBytes
//---------------------------------------------------------------------------//

pub trait WriteBytes: Write {

    fn write_bool(&mut self, b: bool)  -> Result<()> { self.write_u8(u8::from(b)) }
    fn write_u8 (&mut self, v: u8 )    -> Result<()> { WriteBytesExt::write_u8 (self, v).map_err(From::from) }
    fn write_u16(&mut self, v: u16)    -> Result<()> { WriteBytesExt::write_u16::<LittleEndian>(self, v).map_err(From::from) }
    fn write_u24(&mut self, v: u32)    -> Result<()> { WriteBytesExt::write_u24::<LittleEndian>(self, v).map_err(From::from) }
    fn write_u32(&mut self, v: u32)    -> Result<()> { WriteBytesExt::write_u32::<LittleEndian>(self, v).map_err(From::from) }
    fn write_u64(&mut self, v: u64)    -> Result<()> { WriteBytesExt::write_u64::<LittleEndian>(self, v).map_err(From::from) }
    fn write_i8 (&mut self, v: i8 )    -> Result<()> { WriteBytesExt::write_i8 (self, v).map_err(From::from) }
    fn write_i16(&mut self, v: i16)    -> Result<()> { WriteBytesExt::write_i16::<LittleEndian>(self, v).map_err(From::from) }
    fn write_i24(&mut self, v: i32)    -> Result<()> { WriteBytesExt::write_i24::<LittleEndian>(self, v).map_err(From::from) }
    fn write_i32(&mut self, v: i32)    -> Result<()> { WriteBytesExt::write_i32::<LittleEndian>(self, v).map_err(From::from) }
    fn write_i64(&mut self, v: i64)    -> Result<()> { WriteBytesExt::write_i64::<LittleEndian>(self, v).map_err(From::from) }
    fn write_f32(&mut self, v: f32)    -> Result<()> { WriteBytesExt::write_f32::<LittleEndian>(self, v).map_err(From::from) }
    fn write_f64(&mut self, v: f64)    -> Result<()> { WriteBytesExt::write_f64::<LittleEndian>(self, v).map_err(From::from) }

    fn write_cauleb128(&mut self, mut integer: u32, padding: usize) -> Result<()> {
        let mut data = vec![];
        loop {
            let byte = integer & 0x7f;
            data.push(byte as u8 | 0x80);
            if byte != integer { integer >>= 7; }
            else { break; }
        }
        if data.len() < padding { data.resize(padding, 0x80); }
        data.reverse();
        *data.last_mut().unwrap() &= 0x7f;
        self.write_all(&data).map_err(From::from)
    }

    fn write_string_u8(&mut self, s: &str) -> Result<()> {
        self.write_all(s.as_bytes()).map_err(From::from)
    }

    fn write_string_u16(&mut self, s: &str) -> Result<()> {
        s.encode_utf16().try_for_each(|c| self.write_u16(c))
    }

    fn write_sized_string_u8(&mut self, s: &str) -> Result<()> {
        self.write_u16(s.len() as u16)?;
        self.write_string_u8(s)
    }

    fn write_sized_string_u8_u32(&mut self, s: &str) -> Result<()> {
        self.write_u32(s.len() as u32)?;
        self.write_string_u8(s)
    }

    fn write_sized_string_u16(&mut self, s: &str) -> Result<()> {
        self.write_u16(s.encode_utf16().count() as u16)?;
        self.write_string_u16(s)
    }

    fn write_sized_string_u16_u32(&mut self, s: &str) -> Result<()> {
        self.write_u32(s.encode_utf16().count() as u32)?;
        self.write_string_u16(s)
    }
}

impl<W: Write> WriteBytes for W {}
