//! Real private-chain funds, local/offline signing and both optional dust relay settings.
use ed25519_dalek::SigningKey;
use requant_consensus::{
    chain::{mine, Chain},
    params::Network,
    tx::{Input, OutPoint, Output, Tx},
};
use requant_node::mempool::Mempool;
use requant_wallet::{build_payment, build_transfer, fee_for, owner_of, plan_payment, sign_with, Spendable};

fn append(chain: &mut Chain, who: [u8; 32], txs: Vec<Tx>) {
    let (tip, height) = (chain.tip(), chain.height() + 1);
    let mut b = chain.template_on(&tip, &who, txs, chain.net.genesis_time + height * 60);
    let seed = chain.epoch_seed(&tip, height);
    let epoch = chain.epoch(&seed);
    b.claim = mine(&chain.net, &epoch, &b.header, 0, 100_000).unwrap();
    chain.accept(b, u64::MAX / 2).unwrap();
}

#[test]
fn funded_online_offline_and_legacy_plans_preserve_exact_fees_under_both_policies() {
    let key = SigningKey::from_bytes(&[7; 32]);
    let owner = owner_of(&key);
    let mut chain = Chain::new(Network::regtest(), 1);
    for _ in 0..chain.net.maturity {
        append(&mut chain, owner, vec![]);
    }
    let (op, source) = chain.coins_of(&owner).into_iter().min_by_key(|(_, c)| c.height).unwrap();
    let base_fee = fee_for(1, 2, 1);
    let changes = [0, 1, 999, 1000, 1001];
    let mut outputs: Vec<_> =
        changes.iter().map(|change| Output { value: 10_000 + base_fee + change, pkh: owner }).collect();
    outputs.push(Output {
        value: source.output.value - outputs.iter().map(|o| o.value).sum::<u64>() - 10_000,
        pkh: [8; 32],
    });
    let mut funding = Tx::Transfer { inputs: vec![Input::new(op)], outputs };
    funding.sign(&chain.net.chain_id, &[&key]);
    let funding_id = funding.txid();
    append(&mut chain, [8; 32], vec![funding]);
    for (vout, change) in changes.into_iter().enumerate() {
        let op = OutPoint { txid: funding_id, vout: vout as u32 };
        let coin = Spendable { op, value: chain.coin(&op).unwrap().output.value, owner };
        let expected_fee = base_fee + if change < 1000 { change } else { 0 };
        let (online, paid) = build_payment(&chain.net, &key, &[coin], &[([9; 32], 10_000)], 1).unwrap();
        let (mut offline, selected, reviewed) = plan_payment(&[coin], &[([9; 32], 10_000)], 1, owner).unwrap();
        sign_with(&chain.net, &mut offline, &selected, &[(owner, key.clone())].into_iter().collect()).unwrap();
        assert_eq!(online.encode(), offline.encode());
        assert_eq!((paid, reviewed), (expected_fee, expected_fee));
        let legacy = build_transfer(&chain.net, &key, &[coin], &[9; 32], 10_000, base_fee).unwrap();
        for tx in [online, offline, legacy] {
            assert_eq!(tx.outputs()[0], Output { value: 10_000, pkh: [9; 32] });
            assert_eq!(tx.outputs().len(), if change >= 1000 { 2 } else { 1 });
            assert_eq!(coin.value - tx.outputs().iter().map(|o| o.value).sum::<u64>(), expected_fee);
            for strict in [false, true] {
                Mempool::with_policy(1_000_000, strict).add(tx.clone(), &chain).unwrap();
            }
        }
    }
}
