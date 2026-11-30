//! A fast, deterministic hash for the program's lookup tables (the Fx hash of the Rust
//! compiler: a multiply and a rotate per word). The standard library's SipHash resists
//! attacks with chosen keys, which a translator of its user's own sentences does not need,
//! and costs several times more on the short strings NL2KIF looks up. Iteration order of
//! these maps is never output (Java's orders come from [`crate::jre::jmap`]).
//!
//! Major items: [`HashMap`], [`HashSet`], [`FxHasher`].

use std::hash::{BuildHasherDefault, Hasher};

/// A HashMap with the Fx hash.
pub type HashMap<K, V> = std::collections::HashMap<K, V, BuildHasherDefault<FxHasher>>;

/// A HashSet with the Fx hash.
pub type HashSet<K> = std::collections::HashSet<K, BuildHasherDefault<FxHasher>>;

const SEED: u64 = 0x51_7c_c1_b7_27_22_0a_95;

/// The Fx hasher.
#[derive(Default, Clone, Copy)]
pub struct FxHasher {
    hash: u64,
}

impl FxHasher {
    //=======================================
    /// Mix a word into the hash.
    ///
    /// * `word` - the word
    #[inline]
    fn add(&mut self, word: u64) {
        self.hash = (self.hash.rotate_left(5) ^ word).wrapping_mul(SEED);
    }
}

impl Hasher for FxHasher {
    //=======================================
    /// Mix bytes into the hash, eight at a time.
    ///
    /// * `bytes` - the bytes
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut chunks = bytes.chunks_exact(8);
        for chunk in &mut chunks {
            self.add(u64::from_le_bytes(chunk.try_into().unwrap()));
        }
        let rest = chunks.remainder();
        if !rest.is_empty() {
            let mut last = [0u8; 8];
            last[..rest.len()].copy_from_slice(rest);
            self.add(u64::from_le_bytes(last) ^ ((rest.len() as u64) << 56));
        }
    }

    #[inline]
    fn write_u8(&mut self, value: u8) {
        self.add(value as u64);
    }

    #[inline]
    fn write_u32(&mut self, value: u32) {
        self.add(value as u64);
    }

    #[inline]
    fn write_u64(&mut self, value: u64) {
        self.add(value);
    }

    #[inline]
    fn write_usize(&mut self, value: usize) {
        self.add(value as u64);
    }

    //=======================================
    /// The hash.
    ///
    /// Returns it.
    #[inline]
    fn finish(&self) -> u64 {
        self.hash
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookups() {
        let mut map: HashMap<String, usize> = HashMap::default();
        for (index, word) in ["a", "ab", "abcdefgh", "abcdefghi", ""].iter().enumerate() {
            map.insert(word.to_string(), index);
        }
        assert_eq!(map.get("abcdefghi"), Some(&3));
        assert_eq!(map.get(""), Some(&4));
        assert_eq!(map.get("abc"), None);
        let set: HashSet<char> = "hello".chars().collect();
        assert_eq!(set.len(), 4);
    }
}
