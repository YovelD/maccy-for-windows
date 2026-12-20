//! The non-dictionary subset of .NET Binary XML emitted by Maccy's
//! XmlDictionaryWriter. Deliberately schema-driven: an unfamiliar node
//! aborts loading, so a newer profile cannot be silently rewritten.

use super::{Result, invalid};
use uuid::Uuid;

const CONTRACT: &str = "http://schemas.datacontract.org/2004/07/Maccy.Windows";
const SCHEMA: &str = "http://www.w3.org/2001/XMLSchema-instance";
const ARRAYS: &str = "http://schemas.microsoft.com/2003/10/Serialization/Arrays";
const END: u8 = 0x01;
const ELEMENT: u8 = 0x40;
const PREFIX_A: u8 = 0x5e;
const NIL: &[u8] = b"\x2e\x03nil\x86\x01";

pub(super) struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    pub fn root(bytes: &'a [u8], name: &str) -> Result<Self> {
        let mut r = Self(bytes);
        r.start(name)?;
        r.expect(0x08)?;
        r.name(CONTRACT)?;
        r.namespace("i", SCHEMA)?;
        Ok(r)
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (data, rest) = self.0.split_at_checked(n).ok_or_else(invalid)?;
        self.0 = rest;
        Ok(data)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        self.take(N)?.try_into().map_err(|_| invalid())
    }

    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn expect(&mut self, token: u8) -> Result<()> {
        if self.byte()? == token {
            Ok(())
        } else {
            Err(invalid())
        }
    }

    // All contract identifiers and namespace strings have a single-byte
    // MultiByteInt31 length. User data is never encoded as an identifier.
    fn name(&mut self, expected: &str) -> Result<()> {
        let size = self.byte()? as usize;
        if self.take(size)? == expected.as_bytes() {
            Ok(())
        } else {
            Err(invalid())
        }
    }

    fn namespace(&mut self, prefix: &str, namespace: &str) -> Result<()> {
        self.expect(0x09)?;
        self.name(prefix)?;
        self.name(namespace)
    }

    pub fn start(&mut self, name: &str) -> Result<()> {
        self.expect(ELEMENT)?;
        self.name(name)
    }

    pub fn optional(&mut self, name: &str) -> Result<bool> {
        if self.0.starts_with(&[ELEMENT, name.len() as u8])
            && self.0[2..].starts_with(name.as_bytes())
        {
            self.start(name)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub fn end(&mut self) -> Result<()> {
        self.expect(END)
    }

    pub fn finish(mut self) -> Result<()> {
        self.end()?;
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(invalid())
        }
    }

    // The low bit on a text token stands for an implicit EndElement.
    fn close(&mut self, token: u8) -> Result<()> {
        if token & 1 == 0 {
            self.end()?;
        }
        Ok(())
    }

    fn data(&mut self, size_kind: u8) -> Result<&'a [u8]> {
        let size = match size_kind {
            0 => self.byte()? as usize,
            2 => u16::from_le_bytes(self.array()?) as usize,
            4 => u32::from_le_bytes(self.array()?) as usize,
            _ => return Err(invalid()),
        };
        self.take(size)
    }

    fn nil(&mut self) -> bool {
        if let Some(rest) = self.0.strip_prefix(NIL) {
            self.0 = rest;
            true
        } else {
            false
        }
    }

    pub fn required<T: Value>(&mut self, name: &str) -> Result<T> {
        self.start(name)?;
        T::read(self)
    }

    pub fn field<T: Value>(&mut self, name: &str, target: &mut T) -> Result<()> {
        if self.optional(name)? {
            *target = T::read(self)?;
        }
        Ok(())
    }

    pub fn map<T: Value>(
        &mut self,
        name: &str,
        pair: &str,
        mut add: impl FnMut(String, T) -> Result<()>,
    ) -> Result<()> {
        if !self.optional(name)? || self.nil() {
            return Ok(());
        }
        self.namespace("a", ARRAYS)?;
        while self.0.first() == Some(&PREFIX_A) {
            self.expect(PREFIX_A)?;
            self.name(pair)?;
            self.expect(PREFIX_A)?;
            self.name("Key")?;
            let key = String::read(self)?;
            self.expect(PREFIX_A)?;
            self.name("Value")?;
            let value = T::read(self)?;
            self.end()?;
            add(key, value)?;
        }
        self.end()
    }
}

pub(super) struct Writer(Vec<u8>);

impl Writer {
    pub fn root(name: &str, capacity: usize) -> Self {
        let mut w = Self(Vec::with_capacity(capacity));
        w.start(name);
        w.0.push(0x08);
        w.name(CONTRACT);
        w.namespace("i", SCHEMA);
        w
    }

    fn name(&mut self, s: &str) {
        debug_assert!(s.len() < 128);
        self.0.push(s.len() as u8);
        self.0.extend_from_slice(s.as_bytes());
    }

    fn namespace(&mut self, prefix: &str, namespace: &str) {
        self.0.push(0x09);
        self.name(prefix);
        self.name(namespace);
    }

    pub fn start(&mut self, name: &str) {
        self.0.push(ELEMENT);
        self.name(name);
    }

    pub fn end(&mut self) {
        self.0.push(END);
    }

    pub fn finish(mut self) -> Vec<u8> {
        self.end();
        self.0
    }

    fn data(&mut self, kind: u8, value: &[u8]) {
        if value.is_empty() {
            self.end();
            return;
        }
        if let Ok(n) = u8::try_from(value.len()) {
            self.0.extend_from_slice(&[kind + 1, n]);
        } else if let Ok(n) = u16::try_from(value.len()) {
            self.0.push(kind + 3);
            self.0.extend_from_slice(&n.to_le_bytes());
        } else {
            self.0.push(kind + 5);
            self.0
                .extend_from_slice(&(value.len() as u32).to_le_bytes());
        }
        self.0.extend_from_slice(value);
    }

    pub fn field<T: Value>(&mut self, name: &str, value: &T) {
        self.start(name);
        value.write(self)
    }

    pub fn map<'a, K: AsRef<str>, V: Value + 'a>(
        &mut self,
        name: &str,
        pair: &str,
        entries: impl Iterator<Item = (K, &'a V)>,
        required: bool,
    ) {
        let mut entries = entries.peekable();
        if !required && entries.peek().is_none() {
            return;
        }
        self.start(name);
        self.namespace("a", ARRAYS);
        for (key, value) in entries {
            self.0.push(PREFIX_A);
            self.name(pair);
            self.0.push(PREFIX_A);
            self.name("Key");
            self.data(0x98, key.as_ref().as_bytes());
            self.0.push(PREFIX_A);
            self.name("Value");
            value.write(self);
            self.end();
        }
        self.end();
    }
}

pub(super) trait Value: Sized {
    fn read(r: &mut Reader<'_>) -> Result<Self>;
    fn write(&self, w: &mut Writer);
}

impl<T: Value> Value for Option<T> {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        if r.nil() {
            Ok(None)
        } else {
            T::read(r).map(Some)
        }
    }

    fn write(&self, w: &mut Writer) {
        match self {
            Some(value) => value.write(w),
            None => w.0.extend_from_slice(NIL),
        }
    }
}

impl Value for String {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        if r.nil() {
            return Ok(String::new());
        }
        let token = r.byte()?;
        let kind = token & !1;
        let value = match kind {
            0 if token == END => return Ok(String::new()),
            0x80 => "0".into(),
            0x82 => "1".into(),
            0xa8 => String::new(),
            0x98..=0x9c => std::str::from_utf8(r.data(kind - 0x98)?)
                .map_err(|_| invalid())?
                .to_owned(),
            0xb6..=0xba => {
                let bytes = r.data(kind - 0xb6)?;
                let (pairs, remainder) = bytes.as_chunks::<2>();
                if !remainder.is_empty() {
                    return Err(invalid());
                }
                let units = pairs.iter().copied().map(u16::from_le_bytes);
                char::decode_utf16(units)
                    .collect::<std::result::Result<String, _>>()
                    .map_err(|_| invalid())?
            }
            _ => return Err(invalid()),
        };
        r.close(token)?;
        Ok(value)
    }

    fn write(&self, w: &mut Writer) {
        w.data(0x98, self.as_bytes());
    }
}

impl Value for Uuid {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        Uuid::parse_str(&String::read(r)?).map_err(|_| invalid())
    }
    fn write(&self, w: &mut Writer) {
        w.data(
            0x98,
            self.hyphenated()
                .encode_lower(&mut Uuid::encode_buffer())
                .as_bytes(),
        );
    }
}

impl Value for Vec<u8> {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        if r.nil() {
            return Ok(Vec::new());
        }
        // BinaryXmlWriter may split off one or two trailing base64 bytes.
        let mut out = Vec::new();
        loop {
            let token = r.byte()?;
            if token == END {
                break;
            }
            if !(0x9e..=0xa3).contains(&token) {
                return Err(invalid());
            }
            let bytes = r.data((token & !1) - 0x9e)?;
            if out.is_empty() {
                out.reserve_exact(bytes.len() + 2);
            }
            out.extend_from_slice(bytes);
            if token & 1 != 0 {
                break;
            }
        }
        Ok(out)
    }

    fn write(&self, w: &mut Writer) {
        w.data(0x9e, self)
    }
}

impl Value for bool {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        let token = r.byte()?;
        let b = match token & !1 {
            0x84 => false,
            0x86 => true,
            _ => return Err(invalid()),
        };
        r.close(token)?;
        Ok(b)
    }

    fn write(&self, w: &mut Writer) {
        w.0.push(if *self { 0x87 } else { 0x85 });
    }
}

impl Value for i64 {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        let token = r.byte()?;
        let n = match token & !1 {
            0x80 => 0,
            0x82 => 1,
            0x88 => r.byte()? as i8 as i64,
            0x8a => i16::from_le_bytes(r.array()?) as i64,
            0x8c => i32::from_le_bytes(r.array()?) as i64,
            0x8e => i64::from_le_bytes(r.array()?),
            _ => return Err(invalid()),
        };
        r.close(token)?;
        Ok(n)
    }

    fn write(&self, w: &mut Writer) {
        w.0.push(0x8f);
        w.0.extend_from_slice(&self.to_le_bytes());
    }
}

impl Value for i32 {
    fn read(r: &mut Reader<'_>) -> Result<Self> {
        i64::read(r)?.try_into().map_err(|_| invalid())
    }

    fn write(&self, w: &mut Writer) {
        w.0.push(0x8d);
        w.0.extend_from_slice(&self.to_le_bytes());
    }
}
