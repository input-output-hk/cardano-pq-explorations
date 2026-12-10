//! 32-byte hash addresses, SHAKE offsets (shake_offsets.h in the reference).

pub const TYPE_WOTS: u8 = 0;
pub const TYPE_WOTSPK: u8 = 1;
pub const TYPE_HASHTREE: u8 = 2;
pub const TYPE_FORSTREE: u8 = 3;
pub const TYPE_FORSPK: u8 = 4;
pub const TYPE_WOTSPRF: u8 = 5;
pub const TYPE_FORSPRF: u8 = 6;
/// WOTS+C message-compression address (type 7 in the SPHINCS+C fork).
pub const TYPE_COMPRESS_WOTS: u8 = 7;

const OFFSET_LAYER: usize = 3;
const OFFSET_TREE: usize = 8;
const OFFSET_TYPE: usize = 19;
const OFFSET_KP_ADDR: usize = 20;
const OFFSET_CHAIN_ADDR: usize = 27;
const OFFSET_HASH_ADDR: usize = 31;
const OFFSET_TREE_HGT: usize = 27;
const OFFSET_TREE_INDEX: usize = 28;
/// 4-byte WOTS+C counter field in type-7 addresses (SPX_OFFSER_COUNTER in
/// the fork). Overlaps the chain/height byte, which type-7 never uses.
const OFFSET_COUNTER: usize = 24;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Addr([u8; 32]);

impl Addr {
    pub fn new() -> Self {
        Addr([0u8; 32])
    }

    pub fn bytes(&self) -> &[u8; 32] {
        &self.0
    }

    pub fn set_layer(&mut self, layer: u32) {
        self.0[OFFSET_LAYER] = layer as u8;
    }

    pub fn set_tree(&mut self, tree: u64) {
        self.0[OFFSET_TREE..OFFSET_TREE + 8].copy_from_slice(&tree.to_be_bytes());
    }

    pub fn set_type(&mut self, t: u8) {
        self.0[OFFSET_TYPE] = t;
    }

    /// Copies layer and tree (bytes 0..16). Type is deliberately not copied,
    /// matching copy_subtree_addr in the reference.
    pub fn copy_subtree_from(&mut self, other: &Addr) {
        self.0[..OFFSET_TREE + 8].copy_from_slice(&other.0[..OFFSET_TREE + 8]);
    }

    pub fn set_keypair(&mut self, keypair: u32) {
        self.0[OFFSET_KP_ADDR..OFFSET_KP_ADDR + 4].copy_from_slice(&keypair.to_be_bytes());
    }

    /// Copies layer, tree and keypair fields (not the type byte), matching
    /// copy_keypair_addr in the reference.
    pub fn copy_keypair_from(&mut self, other: &Addr) {
        self.0[..OFFSET_TREE + 8].copy_from_slice(&other.0[..OFFSET_TREE + 8]);
        self.0[OFFSET_KP_ADDR..OFFSET_KP_ADDR + 4]
            .copy_from_slice(&other.0[OFFSET_KP_ADDR..OFFSET_KP_ADDR + 4]);
    }

    pub fn set_chain(&mut self, chain: u32) {
        self.0[OFFSET_CHAIN_ADDR] = chain as u8;
    }

    pub fn set_hash(&mut self, hash: u32) {
        self.0[OFFSET_HASH_ADDR] = hash as u8;
    }

    pub fn set_tree_height(&mut self, height: u32) {
        self.0[OFFSET_TREE_HGT] = height as u8;
    }

    pub fn set_tree_index(&mut self, index: u32) {
        self.0[OFFSET_TREE_INDEX..OFFSET_TREE_INDEX + 4].copy_from_slice(&index.to_be_bytes());
    }

    /// Sets the WOTS+C grinding counter (big-endian, type-7 addresses only).
    pub fn set_counter(&mut self, counter: u32) {
        self.0[OFFSET_COUNTER..OFFSET_COUNTER + 4].copy_from_slice(&counter.to_be_bytes());
    }

    /// Re-encodes into the 22-byte compressed layout the SHA-2 instantiation
    /// hashes (sha2_offsets.h): layer 1 byte, tree 8 bytes, type 1 byte,
    /// keypair 4 bytes, then chain/height and index/hash at 17/18..22.
    /// The internal layout is the SHAKE one, so this is a pure byte shuffle.
    ///
    /// Canonical bytes 24..28 map to compressed 14..18: in type-7 addresses
    /// that is the WOTS+C counter (the fork's SHA-2 SPX_OFFSER_COUNTER is
    /// 14); in every other address type bytes 24..26 are zero and byte 27
    /// is the chain/height byte landing at its usual offset 17.
    pub fn compressed(&self) -> [u8; 22] {
        let a = &self.0;
        let mut c = [0u8; 22];
        c[0] = a[OFFSET_LAYER];
        c[1..9].copy_from_slice(&a[OFFSET_TREE..OFFSET_TREE + 8]);
        c[9] = a[OFFSET_TYPE];
        c[10..14].copy_from_slice(&a[OFFSET_KP_ADDR..OFFSET_KP_ADDR + 4]);
        c[14..18].copy_from_slice(&a[OFFSET_COUNTER..OFFSET_COUNTER + 4]);
        c[18..22].copy_from_slice(&a[OFFSET_TREE_INDEX..OFFSET_TREE_INDEX + 4]);
        c
    }
}
