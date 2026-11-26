//! ML-DSA-44 spending with network-specific signature contexts.

use crate::address::{bech32m_decode, bech32m_encode, convert_bits};
use crate::params::{tagged, Network};
use crate::tx::{Hash, Input, OutPoint, Tx, Unlock};
use crate::Error;
use ml_dsa::{Keypair, MlDsa44, Signature, SigningKey, VerifyingKey};

const LAB_CONTEXT: &[u8] = b"requant/pqc-lab/tx/v1";
const TEST_CONTEXT: &[u8] = b"requant/test/ml-dsa-44/tx/v1";
const ADDRESS_PREFIX: &str = "rqpl";

/// Version-2 time locks, condition tag, public key and signature appended to a standard input.
pub const INPUT_EXTENSION_BYTES: u64 = 8 + 4 + 1 + 1312 + 2420;

pub type Key = SigningKey<MlDsa44>;

pub fn key_from_seed(seed: &[u8; 32]) -> Key {
    Key::from_seed(&(*seed).into())
}

pub fn key_owner(key: &Key) -> Hash {
    owner(&key.verifying_key().encode().into())
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Witness {
    pub public: [u8; 1312],
    pub signature: [u8; 2420],
}

pub(crate) fn chain_id() -> Hash {
    tagged("requant/chain", &[b"pqc-lab"])
}

fn context(chain: &Hash) -> Result<&'static [u8], Error> {
    if *chain == chain_id() {
        Ok(LAB_CONTEXT)
    } else if *chain == tagged("requant/chain", &[b"test"]) {
        Ok(TEST_CONTEXT)
    } else {
        Err(Error::Invalid("ML-DSA is disabled on this chain"))
    }
}

pub fn owner(public: &[u8; 1312]) -> Hash {
    tagged("requant/pqc-lab/ml-dsa-44/v1", &[public])
}

pub fn address(key: &SigningKey<MlDsa44>) -> String {
    let hash = key_owner(key);
    let mut data = vec![1];
    data.extend(convert_bits(&hash, 8, 5, true).unwrap());
    bech32m_encode(ADDRESS_PREFIX, &data)
}

pub fn parse_address(address: &str) -> Result<Hash, &'static str> {
    let (prefix, data) = bech32m_decode(address)?;
    if prefix != ADDRESS_PREFIX || data.first() != Some(&1) {
        return Err("unknown ML-DSA address network or version");
    }
    convert_bits(&data[1..], 5, 8, false)
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or("invalid ML-DSA address")
}

pub fn input(prev: OutPoint, key: &SigningKey<MlDsa44>) -> Input {
    let witness = Witness {
        public: key.verifying_key().encode().into(),
        signature: [0; 2420],
    };
    Input {
        unlock: Unlock::MlDsa44(Box::new(witness)),
        ..Input::new(prev)
    }
}

pub fn sign(tx: &mut Tx, index: usize, key: &Key) -> Result<(), Error> {
    sign_on(&Network::pqc_lab(), tx, index, key)
}

pub fn sign_on(net: &Network, tx: &mut Tx, index: usize, key: &Key) -> Result<(), Error> {
    if net.ml_dsa_height.is_none() {
        return Err(Error::Invalid("ML-DSA is disabled on this chain"));
    }
    let domain = context(&net.chain_id)?;
    let sighash = Tx::sighash(&net.chain_id, &tx.txid(), index as u32);
    let Tx::Transfer { inputs, .. } = tx else {
        return Err(Error::Invalid("not a transfer"));
    };
    let Some(Unlock::MlDsa44(witness)) = inputs.get_mut(index).map(|input| &mut input.unlock) else {
        return Err(Error::Invalid("missing ML-DSA input"));
    };
    if witness.public != <[u8; 1312]>::from(key.verifying_key().encode()) {
        return Err(Error::Invalid("wrong ML-DSA signing key"));
    }
    witness.signature = key
        .expanded_key()
        .sign_deterministic(&sighash, domain)
        .map_err(|_| Error::Invalid("ML-DSA signing failed"))?
        .encode()
        .into();
    Ok(())
}

pub(crate) fn verify(chain: &Hash, witness: &Witness, sighash: &Hash) -> Result<(), Error> {
    let domain = context(chain)?;
    let public = VerifyingKey::<MlDsa44>::decode(&witness.public.into());
    let signature = Signature::<MlDsa44>::decode(&witness.signature.into())
        .ok_or(Error::Invalid("bad ML-DSA signature encoding"))?;
    if !public.verify_with_context(sighash, domain, &signature) {
        return Err(Error::Invalid("bad ML-DSA signature"));
    }
    Ok(())
}
