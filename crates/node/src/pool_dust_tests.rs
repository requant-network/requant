//! Funded payout boundaries with the optional relay filter both disabled and enabled.
use super::durability_tests::{cfg, mine_one, node, stop, temp, ALICE, BOB};
use super::*;
use crate::mempool::Mempool;
use requant_consensus::params::Network;

fn fund(st: &mut State, owner: Hash, values: &[u64]) {
    let key = SigningKey::from_bytes(&[0x41; 32]);
    let source = pkh(&key.verifying_key().to_bytes());
    for _ in 0..st.chain.net.maturity {
        mine_one(st, source);
    }
    let (op, coin) = st.chain.coins_of(&source).into_iter().min_by_key(|(_, c)| c.height).unwrap();
    let mut outputs: Vec<_> = values.iter().map(|value| Output { value: *value, pkh: owner }).collect();
    outputs.push(Output { value: coin.output.value - values.iter().sum::<u64>() - 100_000, pkh: source });
    let mut tx = Tx::Transfer { inputs: vec![Input::new(op)], outputs };
    tx.sign(&st.chain.net.chain_id, &[&key]);
    st.process_tx(tx, None).unwrap();
    mine_one(st, source);
}

#[test]
fn exact_payout_change_fee_and_small_credit_boundaries() {
    for strict in [false, true] {
        for change in [0u64, 1, 999, 1000, 1001] {
            let root = temp(&format!("dust-{strict}-{change}"));
            let h = node(&root);
            let mut pool = Pool::new(cfg(), root.join("regtest/pool.json"), Network::regtest().chain_id);
            {
                let mut st = h.shared.lock().unwrap();
                st.mempool = Mempool::with_policy(1_000_000, strict);
                fund(&mut st, pool.owner, &[1000 + 1600 + change]);
                pool.balances.insert(ALICE, 1000);
                pool.balances.insert(BOB, 999);
                pool.miners.insert(ALICE, MinerStats::default());
                pool.miners.insert(BOB, MinerStats::default());
                assert!(pool.save());
                assert!(payout(&mut st, &mut pool));
                let tx = pool.payouts[0].tx.as_ref().unwrap();
                let Tx::Transfer { inputs, outputs } = tx else { unreachable!() };
                assert_eq!(inputs.len(), 1);
                assert_eq!(outputs[0], Output { value: 1000, pkh: ALICE });
                assert_eq!(outputs.len(), if change >= 1000 { 2 } else { 1 });
                assert!(outputs.iter().all(|o| o.value >= DUST_OUTPUT));
                let input_value = st.chain.coin(&inputs[0].prev).unwrap().output.value;
                assert_eq!(
                    input_value - outputs.iter().map(|o| o.value).sum::<u64>(),
                    1600 + if change < 1000 { change } else { 0 }
                );
                assert_eq!(pool.balances.get(&BOB), Some(&999));
                assert!(!pool.balances.contains_key(&ALICE));
                assert_eq!(pool.miners[&ALICE].paid, 1000);
                let txid = tx.txid();
                assert!(st.mempool.contains(&txid));
                mine_one(&mut st, [8; 32]);
                track_payouts(&mut st, &mut pool);
                assert_eq!(pool.payouts[0].status, "confirmed");
                assert_eq!(st.chain.coins_of(&ALICE).iter().map(|(_, c)| c.output.value).sum::<u64>(), 1000);
                assert!(!payout(&mut st, &mut pool), "sub-threshold debt must not be discarded or paid as dust");
                st.pool = Some(pool);
                assert_eq!(stats(&st).unwrap()["min_payout_atoms"], 1000);
                assert_eq!(miner_stats(&st, &BOB).unwrap()["balance"], 999);
            }
            stop(h);
            std::fs::remove_dir_all(root).unwrap();
        }
    }
}

#[test]
fn payout_batches_respect_the_relay_size_limit_and_preserve_unpaid_debt() {
    let root = temp("payout-input-limit");
    let h = node(&root);
    let mut pool = Pool::new(cfg(), root.join("regtest/pool.json"), Network::regtest().chain_id);
    {
        let mut st = h.shared.lock().unwrap();
        st.mempool = Mempool::with_policy(1_000_000, true);
        fund(&mut st, pool.owner, &vec![10_000; 601]);
        // Sufficient total funds, but paying this debt would need 601 inputs.
        pool.balances.insert(ALICE, 5_888_600);
        assert!(!payout(&mut st, &mut pool));
        assert_eq!(pool.balances[&ALICE], 5_888_600);
        assert!(pool.payouts.is_empty());
        // Exactly 600 inputs and 200 recipients fit, including a possible change output.
        pool.balances.clear();
        for i in 0..201u32 {
            let mut who = [0; 32];
            who[..4].copy_from_slice(&i.to_le_bytes());
            pool.balances.insert(who, if i < 200 { 29_194 } else { 1000 });
            pool.miners.insert(who, MinerStats::default());
        }
        assert!(payout(&mut st, &mut pool));
        let tx = pool.payouts[0].tx.as_ref().unwrap();
        let Tx::Transfer { inputs, outputs } = tx else { unreachable!() };
        assert_eq!(inputs.len(), 600);
        assert_eq!(outputs.len(), 200);
        assert!(outputs.iter().all(|o| o.value == 29_194));
        assert!(tx.encode().len() <= MAX_TX_BYTES);
        assert_eq!(6_000_000 - outputs.iter().map(|o| o.value).sum::<u64>(), 161_200);
        assert_eq!(pool.balances.values().sum::<u64>(), 1000);
        assert!(st.mempool.contains(&tx.txid()));
        mine_one(&mut st, [8; 32]);
        track_payouts(&mut st, &mut pool);
        assert_eq!(pool.payouts[0].status, "confirmed");
    }
    stop(h);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn approved_default_depth_requires_ten_active_chain_confirmations() {
    assert_eq!(DEFAULT_PAYOUT_CONFIRMATIONS, 10);
    let root = temp("approved-depth");
    let h = node(&root);
    let mut config = cfg();
    config.payout_confirmations = DEFAULT_PAYOUT_CONFIRMATIONS;
    let mut pool = Pool::new(config, root.join("regtest/pool.json"), Network::regtest().chain_id);
    {
        let mut st = h.shared.lock().unwrap();
        fund(&mut st, pool.owner, &[2600]);
        pool.balances.insert(ALICE, 1000);
        assert!(payout(&mut st, &mut pool));
        for confirmations in 1..=10 {
            mine_one(&mut st, [8; 32]);
            track_payouts(&mut st, &mut pool);
            assert_eq!(payout_confirmations(&st, &pool.payouts[0].txid), confirmations);
            assert_eq!(pool.payouts[0].status, if confirmations < 10 { "confirming" } else { "confirmed" });
        }
    }
    stop(h);
    std::fs::remove_dir_all(root).unwrap();
}
