//! Hash addresses, RFC 8391 §2.5.
//!
//! Every hash call inside XMSS is tweaked by a 32-byte address naming the
//! exact position being computed: which leaf, which WOTS+ chain, which step
//! of that chain, which node of which tree. Two calls anywhere in the
//! structure therefore use different keys and different bitmasks.
//!
//! A flat counter would separate positions well enough to keep the scheme
//! sound on its own terms, which makes the full address easy to skip. It is
//! also where most of the standard's cost lives, since the address is what the
//! two `PRF` calls per hash are computed over.
//!
//! Eight 4-byte words, big-endian:
//!
//! ```text
//!   0        layer address
//!   1-2      tree address (64 bits)
//!   3        type: 0 = OTS hash, 1 = L-tree, 2 = hash tree
//!   4        OTS address  / L-tree address / padding
//!   5        chain address / tree height
//!   6        hash address  / tree index
//!   7        keyAndMask
//! ```
//!
//! Held as bytes rather than as words, because the address is only ever used
//! as the tail of a hash input, and consecutive calls differ in one word.
//! Serializing eight words on each of the two or three calls per position was
//! measurable next to the hashing itself.

/// Address type: a WOTS+ chain hash.
pub const TYPE_OTS: u32 = 0;
/// Address type: compressing a WOTS+ public key to a leaf.
pub const TYPE_LTREE: u32 = 1;
/// Address type: an internal node of the main tree.
pub const TYPE_HASHTREE: u32 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Adrs([u8; 32]);

impl Adrs {
    pub fn new() -> Self {
        Self::default()
    }

    /// The address as the standard serializes it, ready to hash.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    fn set_word(&mut self, i: usize, x: u32) {
        self.0[4 * i..4 * i + 4].copy_from_slice(&x.to_be_bytes());
    }

    fn word(&self, i: usize) -> u32 {
        u32::from_be_bytes(self.0[4 * i..4 * i + 4].try_into().unwrap())
    }

    pub fn set_layer(&mut self, x: u32) {
        self.set_word(0, x);
    }

    pub fn set_tree(&mut self, x: u64) {
        self.0[4..12].copy_from_slice(&x.to_be_bytes());
    }

    /// Setting the type zeroes the four words that follow it, as the RFC
    /// requires: their meaning changes with the type, so stale values from a
    /// previous use would otherwise leak into the tweak.
    pub fn set_type(&mut self, t: u32) {
        self.set_word(3, t);
        self.0[16..32].fill(0);
    }

    pub fn set_ots(&mut self, x: u32) {
        self.set_word(4, x);
    }

    pub fn set_chain(&mut self, x: u32) {
        self.set_word(5, x);
    }

    pub fn set_hash(&mut self, x: u32) {
        self.set_word(6, x);
    }

    pub fn set_ltree(&mut self, x: u32) {
        self.set_word(4, x);
    }

    pub fn set_tree_height(&mut self, x: u32) {
        self.set_word(5, x);
    }

    pub fn set_tree_index(&mut self, x: u32) {
        self.set_word(6, x);
    }

    pub fn tree_index(&self) -> u32 {
        self.word(6)
    }

    /// The last word, and the only one that changes between the two or three
    /// hash calls made at a single position, so it is written as one byte.
    pub fn set_key_and_mask(&mut self, x: u32) {
        debug_assert!(x < 256);
        self.0[28..31].fill(0);
        self.0[31] = x as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_serialize_big_endian() {
        let mut a = Adrs::new();
        a.set_layer(1);
        a.set_tree(0x0203_0405_0607_0809);
        a.set_type(TYPE_LTREE);
        let b = a.as_bytes();
        assert_eq!(&b[0..4], &[0, 0, 0, 1]);
        assert_eq!(&b[4..12], &[2, 3, 4, 5, 6, 7, 8, 9]);
        assert_eq!(&b[12..16], &[0, 0, 0, 1]);
    }

    #[test]
    fn set_type_clears_the_following_words() {
        let mut a = Adrs::new();
        a.set_type(TYPE_OTS);
        a.set_ots(7);
        a.set_chain(9);
        a.set_hash(11);
        a.set_key_and_mask(1);
        a.set_type(TYPE_HASHTREE);
        assert_eq!(a.as_bytes()[16..32], [0u8; 16]);
    }

    #[test]
    fn key_and_mask_occupies_the_last_word() {
        let mut a = Adrs::new();
        a.set_type(TYPE_OTS);
        a.set_key_and_mask(2);
        assert_eq!(&a.as_bytes()[28..32], &[0, 0, 0, 2]);
        a.set_key_and_mask(0);
        assert_eq!(&a.as_bytes()[28..32], &[0, 0, 0, 0]);
    }

    #[test]
    fn tree_index_round_trips() {
        let mut a = Adrs::new();
        a.set_type(TYPE_HASHTREE);
        a.set_tree_index(0xdead_beef);
        assert_eq!(a.tree_index(), 0xdead_beef);
    }
}
