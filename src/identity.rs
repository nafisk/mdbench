//! Versioned content identities are independent of display names and activity IDs.
//! Each node hashes a domain, type and length-prefixed bytes or fixed-width child IDs.
use sha2::{Digest as _, Sha256};
use std::{
    collections::BTreeMap,
    fmt,
    fs::File,
    io::{self, Read},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Digest([u8; 32]);

fn field(hash: &mut Sha256, bytes: &[u8]) {
    hash.update((bytes.len() as u64).to_be_bytes());
    hash.update(bytes);
}

fn node(kind: &str, count: usize) -> Sha256 {
    let mut hash = Sha256::new();
    hash.update(b"mdbench\0v1\0");
    field(&mut hash, kind.as_bytes());
    hash.update((count as u64).to_be_bytes());
    hash
}

impl Digest {
    /// SHA-256 of an already canonical, versioned document.
    pub fn document(bytes: &[u8]) -> Self {
        Self(Sha256::digest(bytes).into())
    }

    fn scalar(kind: &str, bytes: &[u8]) -> Self {
        Self(
            node(kind, bytes.len())
                .chain_update(bytes)
                .finalize()
                .into(),
        )
    }

    pub fn bytes(bytes: &[u8]) -> Self {
        Self::scalar("bytes", bytes)
    }
    pub fn text(text: &str) -> Self {
        Self::scalar("text", text.as_bytes())
    }
    pub fn integer(n: i128) -> Self {
        Self::scalar("integer", &n.to_be_bytes())
    }
    pub fn boolean(b: bool) -> Self {
        Self::scalar("boolean", &[u8::from(b)])
    }

    pub fn list(items: &[Digest]) -> Self {
        let mut hash = node("list", items.len());
        for item in items {
            hash.update(item.0);
        }
        Self(hash.finalize().into())
    }

    /// Unique, sorted UTF-8 keys. Reject duplicates before constructing the map.
    pub fn record(name: &str, fields: &BTreeMap<String, Digest>) -> Self {
        let mut hash = node("record", fields.len());
        field(&mut hash, name.as_bytes());
        for (key, value) in fields {
            field(&mut hash, key.as_bytes());
            hash.update(value.0);
        }
        Self(hash.finalize().into())
    }
}

/// The entry point has the same logical name even if the user moves or renames it.
pub fn skill(entry: &[u8], reviewed_files: &BTreeMap<String, Digest>, delivery: &str) -> Digest {
    Digest::record(
        "skill",
        &BTreeMap::from([
            ("entry".into(), Digest::bytes(entry)),
            ("files".into(), Digest::record("files", reviewed_files)),
            ("delivery".into(), Digest::text(delivery)),
        ]),
    )
}

/// Members bind namespaced case IDs and revisions. Selection binds source pins and policy.
pub fn suite(selection: Digest, members: &[Digest]) -> Digest {
    Digest::record(
        "suite",
        &BTreeMap::from([
            ("selection".into(), selection),
            ("members".into(), Digest::list(members)),
        ]),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ActivityId([u8; 16]);

impl ActivityId {
    /// Local activity IDs have no authorization semantics. Fail closed on entropy errors.
    pub fn new() -> io::Result<Self> {
        let mut bytes = [0; 16];
        File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        Ok(Self(bytes))
    }
}

fn hex(f: &mut fmt::Formatter<'_>, bytes: &[u8]) -> fmt::Result {
    for byte in bytes {
        write!(f, "{byte:02x}")?;
    }
    Ok(())
}
impl fmt::Display for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        hex(f, &self.0)
    }
}
impl fmt::Display for ActivityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        hex(f, &self.0)
    }
}

fn decode_hex<const N: usize>(text: &str) -> Result<[u8; N], &'static str> {
    if text.len() != 2 * N
        || !text
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err("Invalid identifier length");
    }
    let mut bytes = [0; N];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte =
            u8::from_str_radix(&text[2 * i..2 * i + 2], 16).map_err(|_| "Invalid identifier")?;
    }
    Ok(bytes)
}

impl std::str::FromStr for ActivityId {
    type Err = &'static str;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        decode_hex(s).map(Self)
    }
}
impl std::str::FromStr for Digest {
    type Err = &'static str;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        decode_hex(s).map(Self)
    }
}
impl serde::Serialize for ActivityId {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl serde::Serialize for Digest {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for ActivityId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        decode_hex(&String::deserialize(d)?)
            .map(Self)
            .map_err(serde::de::Error::custom)
    }
}

impl<'de> serde::Deserialize<'de> for Digest {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        decode_hex(&String::deserialize(d)?)
            .map(Self)
            .map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::DirBuilderExt;

    #[test]
    fn canonical_record_matches_independent_vector() {
        let entries = [
            ("a".to_string(), Digest::text("first")),
            ("b".to_string(), Digest::text("second")),
        ];
        let map = BTreeMap::from(entries.clone());
        let reversed = entries.into_iter().rev().collect();
        let id = Digest::record("example", &map);
        assert_eq!(id, Digest::record("example", &reversed));
        // Independently encoded using Python hashlib and big-endian length prefixes.
        assert_eq!(
            id.to_string(),
            "8f205227b849f39959d7ffc91209033622a796ecd06b605cae2a7e97cd825cf6"
        );
        assert_ne!(id, Digest::record("other", &map));
        assert_ne!(Digest::bytes(b"1"), Digest::text("1"));
        assert_ne!(Digest::boolean(true), Digest::integer(1));
        assert_ne!(
            Digest::list(&[Digest::text("ab"), Digest::text("c")]),
            Digest::list(&[Digest::text("a"), Digest::text("bc")])
        );
    }

    #[test]
    fn moving_a_skill_preserves_its_identity_but_changing_contents_does_not() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("mdbench-{}", ActivityId::new()?));
        std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
        let original = dir.join("SKILL.md");
        let moved = dir.join("renamed.md");
        let snapshot = |p: &std::path::Path| -> io::Result<_> {
            Ok(skill(&std::fs::read(p)?, &BTreeMap::new(), "instruction"))
        };
        std::fs::write(&original, b"review\n")?;
        let before = snapshot(&original)?;
        std::fs::rename(original, &moved)?;
        assert_eq!(snapshot(&moved)?, before);
        std::fs::write(&moved, b"review\r\n")?;
        assert_ne!(snapshot(&moved)?, before);
        std::fs::remove_file(moved)?;
        std::fs::remove_dir(dir)?;
        let files = BTreeMap::from([("example.txt".into(), Digest::bytes(b"guide"))]);
        assert_ne!(before, skill(b"review\n", &files, "instruction"));
        assert_ne!(before, skill(b"review\n", &BTreeMap::new(), "native"));
        Ok(())
    }

    #[test]
    fn same_suite_distinct_launches() -> io::Result<()> {
        let selection = Digest::text("fixed");
        let a = Digest::text("one");
        let b = Digest::text("two");
        let launch = || -> io::Result<_> { Ok((suite(selection, &[a, b]), ActivityId::new()?)) };
        let (first, run1) = launch()?;
        let (second, run2) = launch()?;
        assert_eq!(first, second);
        assert_ne!(run1, run2);
        assert_ne!(first, suite(selection, &[b, a]));
        assert_ne!(first, suite(Digest::text("other"), &[a, b]));
        assert_ne!(first, suite(selection, &[a, Digest::text("changed")]));
        Ok(())
    }
}
