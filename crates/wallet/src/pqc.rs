//! Dedicated encrypted single-key payments for the private pqc-lab chain.

use crate::{decrypt_secret, encrypt_secret, plan_payment_with_fee, transfer_size, Spendable, MIN_FEE};
use requant_consensus::pqc;
use requant_consensus::tx::{Hash, Tx};
use requant_node::mempool::MAX_TX_BYTES;
use zeroize::Zeroizing;

const TAG: &str = "requant-pqc-lab:1:argon2id";

pub fn seal(seed: &[u8; 32], pass: &str, salt: &[u8; 16], nonce: &[u8; 24]) -> Result<String, String> {
    if pass.is_empty() {
        return Err("ML-DSA key files require a passphrase".into());
    }
    encrypt_secret(TAG, seed, pass, salt, nonce)
}

pub fn open(text: &str, pass: &str) -> Result<pqc::Key, String> {
    if !text.trim().strip_prefix(TAG).is_some_and(|tail| tail.starts_with(':')) {
        return Err("not an encrypted pqc-lab key".into());
    }
    let seed = Zeroizing::new(
        decrypt_secret(TAG, text, Some(pass)).map_err(|_| "wrong passphrase or damaged pqc-lab key")?,
    );
    Ok(pqc::key_from_seed(&seed))
}

pub fn plan(
    key: &pqc::Key,
    coins: &[Spendable],
    to: Hash,
    amount: u64,
    rate: u64,
) -> Result<(Tx, Vec<Spendable>, u64), String> {
    let owner = pqc::key_owner(key);
    if coins.iter().any(|coin| coin.owner != owner) {
        return Err("a coin does not belong to the ML-DSA key".into());
    }
    // Reserve space for change and the full signed witness before deciding the fee.
    let size = |inputs| transfer_size(inputs, 2) + pqc::INPUT_EXTENSION_BYTES * inputs as u64;
    let max_inputs = (MAX_TX_BYTES as u64 - size(0)) / (size(1) - size(0));
    let (mut tx, chosen, fee) = plan_payment_with_fee(coins, &[(to, amount)], owner, max_inputs as usize, |n| {
        size(n).saturating_mul(rate).max(MIN_FEE)
    })?;
    if let Tx::Transfer { inputs, .. } = &mut tx {
        *inputs = chosen.iter().map(|coin| pqc::input(coin.op, key)).collect();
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
}
