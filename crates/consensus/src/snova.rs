//! SNOVA-I-K v3.1 spending with chain-specific transaction signatures.

use crate::address::{bech32m_decode, bech32m_encode, convert_bits};
use crate::params::{tagged, Network};
use crate::tx::{Hash, Input, OutPoint, Tx, Unlock};
use crate::Error;
use std::sync::{Once, OnceLock};
use zeroize::Zeroizing;

pub const PUBLIC_BYTES: usize = 376;
pub const SIGNATURE_BYTES: usize = 528;
pub const INPUT_EXTENSION_BYTES: u64 = (8 + 4 + 1 + PUBLIC_BYTES + SIGNATURE_BYTES) as u64;
const PREFIX: &str = "rqsl";

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Witness {
    pub public: [u8; PUBLIC_BYTES],
    pub signature: [u8; SIGNATURE_BYTES],
}

pub struct Key {
    public: [u8; PUBLIC_BYTES],
    secret: Zeroizing<[u8; 96]>,
}

unsafe extern "C" {
    fn rqsn_ref_init();
    fn rqsn_ref_keypair(pk: *mut u8, sk: *mut u8, seed: *const u8) -> i32;
    fn rqsn_ref_sign(sk: *const u8, sig: *mut u8, message: *const u8, salt: *const u8) -> i32;
    fn rqsn_ref_verify(pk: *const u8, sig: *const u8, message: *const u8) -> i32;
}

#[cfg(snova_simd)]
unsafe extern "C" {
    fn rqsn_avx2_init();
    fn rqsn_avx2_verify(pk: *const u8, sig: *const u8, message: *const u8) -> i32;
    fn rqsn_avx512_init();
    fn rqsn_avx512_verify(pk: *const u8, sig: *const u8, message: *const u8) -> i32;
}

type Verifier = unsafe extern "C" fn(*const u8, *const u8, *const u8) -> i32;
type Backend = (&'static str, Verifier);
static REF_INIT: Once = Once::new();
static VERIFY_BACKEND: OnceLock<Backend> = OnceLock::new();

fn init_ref() {
    // Publish the backend's read-only tables to every FFI caller before using them.
    REF_INIT.call_once(|| unsafe { rqsn_ref_init() });
}

#[cfg(snova_simd)]
fn has_avx512() -> bool {
    std::is_x86_feature_detected!("avx2")
        && std::is_x86_feature_detected!("avx512f")
        && std::is_x86_feature_detected!("avx512bw")
        && std::is_x86_feature_detected!("avx512dq")
        && std::is_x86_feature_detected!("avx512vl")
}

#[cfg(snova_simd)]
fn avx512() -> Backend {
    static INIT: Once = Once::new();
    // Call only after checking CPU and operating system support for the vector state.
    INIT.call_once(|| unsafe { rqsn_avx512_init() });
    ("avx512", rqsn_avx512_verify)
}

#[cfg(snova_simd)]
fn avx2() -> Backend {
    static INIT: Once = Once::new();
    INIT.call_once(|| unsafe { rqsn_avx2_init() });
    ("avx2", rqsn_avx2_verify)
}

fn backend() -> Backend {
    *VERIFY_BACKEND.get_or_init(|| {
        #[cfg(snova_simd)]
        {
            if has_avx512() {
                return avx512();
            }
            if std::is_x86_feature_detected!("avx2") {
                return avx2();
            }
        }
        init_ref();
        ("portable", rqsn_ref_verify)
    })
}

pub fn verification_backend() -> &'static str {
    backend().0
}

pub(crate) fn chain_id() -> Hash {
    tagged("requant/chain", &[b"snova-lab"])
}

fn supports_chain(chain: &Hash) -> bool {
    *chain == chain_id() || *chain == tagged("requant/chain", &[b"test"])
}

pub fn owner(public: &[u8; PUBLIC_BYTES]) -> Hash {
    tagged("requant/snova-i-k/owner/v1", &[public])
}

impl Key {
    pub fn from_seed(seed: &[u8; 32]) -> Result<Self, Error> {
        // Convert the encrypted 32-byte wallet seed into SNOVA's two independent seeds.
        let mut entropy = Zeroizing::new([0; 48]);
        entropy[..16].copy_from_slice(&tagged("requant/snova-i-k/public-seed/v1", &[seed])[..16]);
        let private = Zeroizing::new(tagged("requant/snova-i-k/private-seed/v1", &[seed]));
        entropy[16..].copy_from_slice(&private[..]);
        Self::from_entropy(&entropy)
    }

    fn from_entropy(entropy: &[u8; 48]) -> Result<Self, Error> {
        let mut key = Self { public: [0; PUBLIC_BYTES], secret: Zeroizing::new([0; 96]) };
        init_ref();
        // The C bridge statically checks the sizes and reads or writes only these buffers.
        if unsafe { rqsn_ref_keypair(key.public.as_mut_ptr(), key.secret.as_mut_ptr(), entropy.as_ptr()) } != 0 {
            return Err(Error::Invalid("SNOVA key generation failed"));
        }
        Ok(key)
    }

    pub fn owner(&self) -> Hash {
        owner(&self.public)
    }

    pub fn address(&self) -> String {
        let mut data = vec![1];
        data.extend(convert_bits(&self.owner(), 8, 5, true).unwrap());
        bech32m_encode(PREFIX, &data)
    }

    pub fn input(&self, prev: OutPoint) -> Input {
        let witness = Witness { public: self.public, signature: [0; SIGNATURE_BYTES] };
        Input { unlock: Unlock::SnovaIk(Box::new(witness)), ..Input::new(prev) }
    }

    pub fn sign(&self, net: &Network, tx: &mut Tx, index: usize) -> Result<(), Error> {
        if net.snova_height.is_none() || !supports_chain(&net.chain_id) {
            return Err(Error::Invalid("SNOVA is disabled on this chain"));
        }
        let message = Tx::sighash(&net.chain_id, &tx.txid(), index as u32);
        let Tx::Transfer { inputs, .. } = tx else {
            return Err(Error::Invalid("not a transfer"));
        };
        let Some(Unlock::SnovaIk(witness)) = inputs.get_mut(index).map(|input| &mut input.unlock) else {
            return Err(Error::Invalid("missing SNOVA input"));
        };
        if witness.public != self.public {
            return Err(Error::Invalid("wrong SNOVA signing key"));
        }
        let mut salt = [0; 16];
        getrandom::fill(&mut salt).map_err(|_| Error::Invalid("SNOVA signing randomness unavailable"))?;
        self.sign_message(&mut witness.signature, &message, &salt)
    }

    fn sign_message(
        &self,
        signature: &mut [u8; SIGNATURE_BYTES],
        message: &Hash,
        salt: &[u8; 16],
    ) -> Result<(), Error> {
        // A Key can only be constructed after the portable backend's one-time initialization.
        if unsafe { rqsn_ref_sign(self.secret.as_ptr(), signature.as_mut_ptr(), message.as_ptr(), salt.as_ptr()) } != 0
        {
            return Err(Error::Invalid("SNOVA signing failed"));
        }
        Ok(())
    }
}

pub fn parse_address(address: &str) -> Result<Hash, &'static str> {
    let (prefix, data) = bech32m_decode(address)?;
    if prefix != PREFIX || data.first() != Some(&1) {
        return Err("unknown SNOVA address network or version");
    }
    convert_bits(&data[1..], 5, 8, false).and_then(|bytes| bytes.try_into().ok()).ok_or("invalid SNOVA address")
}

fn verify_with(verify: Verifier, witness: &Witness, message: &Hash) -> Result<(), Error> {
    // Each backend is initialized before use and reads only the fixed-size input buffers.
    if unsafe { verify(witness.public.as_ptr(), witness.signature.as_ptr(), message.as_ptr()) } != 0 {
        return Err(Error::Invalid("bad SNOVA signature"));
    }
    Ok(())
}

pub(crate) fn verify(chain: &Hash, witness: &Witness, message: &Hash) -> Result<(), Error> {
    if !supports_chain(chain) {
        return Err(Error::Invalid("SNOVA is disabled on this chain"));
    }
    verify_with(backend().1, witness, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::{genesis, Block};
    use crate::tx::Output;
    use std::time::Instant;

    fn check_backend((name, verify): Backend, witness: &Witness, message: &Hash) {
        verify_with(verify, witness, message).unwrap_or_else(|err| panic!("{name}: {err}"));
        let mut altered = message.to_owned();
        altered[0] ^= 1;
        assert!(verify_with(verify, witness, &altered).is_err(), "{name}");
        let mut altered = witness.clone();
        altered.signature[0] ^= 1;
        assert!(verify_with(verify, &altered, message).is_err(), "{name}");
    }

    #[test]
    fn snova_backends_agree() {
        let key = Key::from_seed(&[27; 32]).unwrap();
        let mut witness = Witness { public: key.public, signature: [0; SIGNATURE_BYTES] };
        let message = [19; 32];
        key.sign_message(&mut witness.signature, &message, &[37; 16]).unwrap();
        check_backend(("portable", rqsn_ref_verify), &witness, &message);
        #[cfg(snova_simd)]
        {
            if std::is_x86_feature_detected!("avx2") {
                check_backend(avx2(), &witness, &message);
            }
            if has_avx512() {
                check_backend(avx512(), &witness, &message);
                assert_eq!(verification_backend(), "avx512");
            } else if std::is_x86_feature_detected!("avx2") {
                assert_eq!(verification_backend(), "avx2");
            }
        }
        println!("snova_backend={}", verification_backend());
    }

    fn signed_block(net: &Network, transfers: u32) -> Block {
        let keys = [23, 24, 25, 26, 27].map(|seed| Key::from_seed(&[seed; 32]).unwrap());
        let mut block = genesis(net);
        for index in 0..transfers {
            let key = &keys[index as usize % keys.len()];
            let mut tx = Tx::Transfer {
                inputs: vec![key.input(OutPoint { txid: [8; 32], vout: index })],
                outputs: vec![Output { value: 50_000, pkh: [9; 32] }],
            };
            key.sign(net, &mut tx, 0).unwrap();
            block.txs.push(tx);
        }
        block.header.tx_root = crate::block::tx_root(&block.txs);
        block
    }

    #[test]
    fn snova_parallel_block_signature_checks_match_serial_results() {
        let net = Network::snova_lab();
        let block = signed_block(&net, 129);
        let wire = block.encode();
        let mut decoded = Block::decode(&wire, &net).unwrap();
        assert_eq!(decoded, block);
        for threads in [1, 2, 4] {
            decoded.check_signatures(&net, threads).unwrap();
        }
        assert!(decoded.check_signatures(&Network::test(), 4).is_err());
        let Tx::Transfer { inputs, .. } = &mut decoded.txs[80] else { unreachable!() };
        let Unlock::SnovaIk(witness) = &mut inputs[0].unlock else { unreachable!() };
        witness.signature[0] ^= 1;
        for threads in [1, 2, 4] {
            assert_eq!(decoded.check_signatures(&net, threads), Err(Error::Invalid("bad SNOVA signature")));
        }
    }

    #[test]
    fn snova_parallel_block_checks_inputs_in_a_single_transfer() {
        let net = Network::snova_lab();
        let key = Key::from_seed(&[23; 32]).unwrap();
        let mut transfer = Tx::Transfer {
            inputs: (0..97).map(|vout| key.input(OutPoint { txid: [8; 32], vout })).collect(),
            outputs: vec![Output { value: 50_000, pkh: [9; 32] }],
        };
        for index in 0..97 {
            key.sign(&net, &mut transfer, index).unwrap();
        }
        let mut block = genesis(&net);
        block.txs.push(transfer);
        block.check_signatures(&net, 1).unwrap();
        block.check_signatures(&net, 4).unwrap();
        let Tx::Transfer { inputs, .. } = &mut block.txs[1] else { unreachable!() };
        inputs[60].sig[0] = 1;
        assert_eq!(block.check_signatures(&net, 4), Err(Error::Invalid("noncanonical SNOVA input")));
    }

    #[test]
    #[ignore = "near-limit block signature benchmark"]
    fn snova_block_signature_timing() {
        let net = Network::snova_lab();
        let block = signed_block(&net, 956);
        let bytes = block.encode().len();
        assert!(bytes <= crate::params::MAX_BLOCK_BYTES);
        for threads in [1, 2, 4] {
            let mut intervals = Vec::with_capacity(9);
            for _ in 0..9 {
                let start = Instant::now();
                block.check_signatures(&net, threads).unwrap();
                intervals.push(start.elapsed());
            }
            intervals.sort_unstable();
            println!(
                "snova_backend={} transfers=956 bytes={bytes} threads={threads} median_ms={:.3}",
                verification_backend(),
                intervals[4].as_secs_f64() * 1_000.0
            );
        }
    }
}
