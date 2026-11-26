//! Dedicated encrypted single-key payments for the private post-quantum labs.

use crate::{decrypt_secret, encrypt_secret, plan_payment_with_fee, transfer_size, Spendable, MIN_FEE};
use requant_consensus::params::Network;
use requant_consensus::tx::{Hash, Input, OutPoint, Tx};
use requant_consensus::{pqc, snova, Error};
use requant_node::mempool::MAX_TX_BYTES;
use zeroize::Zeroizing;

const TAG: &str = "requant-pqc-lab:1:argon2id";
const SNOVA_TAG: &str = "requant-snova-lab:1:argon2id";

pub fn seal(seed: &[u8; 32], pass: &str, salt: &[u8; 16], nonce: &[u8; 24]) -> Result<String, String> {
    seal_with_tag(TAG, seed, pass, salt, nonce)
}

pub fn open(text: &str, pass: &str) -> Result<pqc::Key, String> {
    let seed = open_seed(TAG, text, pass)?;
    Ok(pqc::key_from_seed(&seed))
}

fn seal_with_tag(tag: &str, seed: &[u8; 32], pass: &str, salt: &[u8; 16], nonce: &[u8; 24]) -> Result<String, String> {
    if pass.is_empty() {
        return Err("post-quantum key files require a passphrase".into());
    }
    encrypt_secret(tag, seed, pass, salt, nonce)
}

fn open_seed(tag: &str, text: &str, pass: &str) -> Result<Zeroizing<[u8; 32]>, String> {
    if !text.trim().strip_prefix(tag).is_some_and(|tail| tail.starts_with(':')) {
        return Err("encrypted key file is for another network or format".into());
    }
    decrypt_secret(tag, text, Some(pass))
        .map(Zeroizing::new)
        .map_err(|_| "wrong passphrase or damaged post-quantum key".into())
}

pub enum LabKey {
    MlDsa(Box<pqc::Key>),
    Snova(Box<snova::Key>),
}

impl LabKey {
    pub fn create(
        net: &Network,
        seed: &[u8; 32],
        pass: &str,
        salt: &[u8; 16],
        nonce: &[u8; 24],
    ) -> Result<(Self, String), String> {
        let (key, enc) = if net.is_snova_lab() {
            let key = snova::Key::from_seed(seed).map_err(|err| err.to_string())?;
            (Self::Snova(Box::new(key)), seal_with_tag(SNOVA_TAG, seed, pass, salt, nonce)?)
        } else if net.is_pqc_lab() {
            (Self::MlDsa(Box::new(pqc::key_from_seed(seed))), seal(seed, pass, salt, nonce)?)
        } else {
            return Err("requires a post-quantum lab network".into());
        };
        Ok((key, enc))
    }

    pub fn open(net: &Network, text: &str, pass: &str) -> Result<Self, String> {
        if net.is_snova_lab() {
            let seed = open_seed(SNOVA_TAG, text, pass)?;
            snova::Key::from_seed(&seed).map(Box::new).map(Self::Snova).map_err(|err| err.to_string())
        } else if net.is_pqc_lab() {
            open(text, pass).map(Box::new).map(Self::MlDsa)
        } else {
            Err("requires a post-quantum lab network".into())
        }
    }

    pub fn address(&self) -> String {
        match self {
            Self::MlDsa(key) => pqc::address(key),
            Self::Snova(key) => key.address(),
        }
    }

    pub fn owner(&self) -> Hash {
        match self {
            Self::MlDsa(key) => pqc::key_owner(key),
            Self::Snova(key) => key.owner(),
        }
    }

    pub fn sign(&self, net: &Network, tx: &mut Tx, index: usize) -> Result<(), Error> {
        match self {
            Self::MlDsa(key) => pqc::sign_on(net, tx, index, key),
            Self::Snova(key) => key.sign(net, tx, index),
        }
    }

    pub fn plan(
        &self,
        coins: &[Spendable],
        to: Hash,
        amount: u64,
        rate: u64,
    ) -> Result<(Tx, Vec<Spendable>, u64), String> {
        match self {
            Self::MlDsa(key) => plan(key, coins, to, amount, rate),
            Self::Snova(key) => {
                plan_with_witness(coins, to, amount, rate, key.owner(), snova::INPUT_EXTENSION_BYTES, |op| {
                    key.input(op)
                })
            }
        }
    }
}

pub fn plan(
    key: &pqc::Key,
    coins: &[Spendable],
    to: Hash,
    amount: u64,
    rate: u64,
) -> Result<(Tx, Vec<Spendable>, u64), String> {
    plan_with_witness(coins, to, amount, rate, pqc::key_owner(key), pqc::INPUT_EXTENSION_BYTES, |op| {
        pqc::input(op, key)
    })
}

fn plan_with_witness(
    coins: &[Spendable],
    to: Hash,
    amount: u64,
    rate: u64,
    owner: Hash,
    extension: u64,
    input: impl Fn(OutPoint) -> Input,
) -> Result<(Tx, Vec<Spendable>, u64), String> {
    if coins.iter().any(|coin| coin.owner != owner) {
        return Err("a coin does not belong to the signing key".into());
    }
    // Reserve space for change and the full signed witness before deciding the fee.
    let size = |inputs| transfer_size(inputs, 2) + extension * inputs as u64;
    let max_inputs = (MAX_TX_BYTES as u64 - size(0)) / (size(1) - size(0));
    let (mut tx, chosen, fee) = plan_payment_with_fee(coins, &[(to, amount)], owner, max_inputs as usize, |n| {
        size(n).saturating_mul(rate).max(MIN_FEE)
    })?;
    if let Tx::Transfer { inputs, .. } = &mut tx {
        *inputs = chosen.iter().map(|coin| input(coin.op)).collect();
    }
    Ok((tx, chosen, fee))
}

#[cfg(test)]
mod tests {
    use super::*;
    use requant_consensus::params::Network;
    use requant_consensus::tx::OutPoint;

    #[test]
    fn pqc_payment_pays_for_the_full_witness_and_checks_the_network() {
        let key = pqc::key_from_seed(&[7; 32]);
        let change = pqc::key_owner(&key);
        let coin = Spendable { op: OutPoint { txid: [3; 32], vout: 0 }, value: 100_000, owner: change };
        let (mut tx, chosen, fee) = plan(&key, &[coin], [5; 32], 2_000, 5).unwrap();
        assert_eq!(chosen.len(), 1);
        assert_eq!(tx.outputs()[1].pkh, change);
        let size = tx.encode().len();
        assert!(fee >= size as u64 * 5);
        pqc::sign(&mut tx, 0, &key).unwrap();
        assert_eq!(tx.encode().len(), size);
        tx.check_standalone(&Network::pqc_lab().chain_id).unwrap();
        assert!(tx.check_standalone(&Network::test().chain_id).is_err());
        assert!(tx.check_standalone(&Network::regtest().chain_id).is_err());
    }

    #[test]
    fn pqc_key_recovery_preserves_the_owner() {
        let seed = [7; 32];
        let enc = seal(&seed, "example passphrase", &[1; 16], &[2; 24]).unwrap();
        let key = open(&enc, "example passphrase").unwrap();
        assert_eq!(pqc::key_owner(&key), pqc::key_owner(&pqc::key_from_seed(&seed)));
        assert!(open(&crate::hexs(&seed), "example passphrase").is_err());
        assert!(open(&enc, "incorrect").is_err());
        assert!(crate::decrypt_key(&enc, Some("example passphrase")).is_err());
    }

    #[test]
    fn snova_wallet_recovers_and_pays_only_on_its_network() {
        let net = Network::snova_lab();
        let pass = "test passphrase";
        let (original, backup) = LabKey::create(&net, &[7; 32], pass, &[1; 16], &[2; 24]).unwrap();
        let restored = LabKey::open(&net, &backup, pass).unwrap();
        assert_eq!(original.address(), restored.address());
        assert!(LabKey::open(&net, &backup, "wrong passphrase").is_err());
        assert!(LabKey::open(&Network::pqc_lab(), &backup, pass).is_err());
        assert!(crate::parse_address(&Network::test(), &restored.address()).is_err());
        assert_eq!(crate::parse_address(&net, &restored.address()), Ok(restored.owner()));

        let coin = Spendable { op: OutPoint { txid: [3; 32], vout: 0 }, value: 100_000, owner: restored.owner() };
        let (mut tx, _, fee) = restored.plan(&[coin], [5; 32], 2_000, 5).unwrap();
        restored.sign(&net, &mut tx, 0).unwrap();
        // The shared fee estimator reserves three bytes for each count. Both counts take one here.
        assert_eq!(fee, (tx.encode().len() as u64 + 4) * 5);
        tx.check_standalone(&net.chain_id).unwrap();
        assert!(tx.check_standalone(&Network::test().chain_id).is_err());
    }
}
