//! A local cache must not carry validation results across activation schedules.
use requant_consensus::{chain::Chain, params::Network};

#[test]
fn snapshot_refuses_changed_activation_schedule() {
    let mut net = Network::regtest();
    net.ml_dsa_height = Some(8);
    net.snova_height = Some(12);
    let bytes = Chain::new(net.clone(), 1).snapshot();
    assert!(Chain::restore(net.clone(), 4, &bytes).is_ok());
    let mut variants = Vec::new();
    let mut changed = net.clone();
    changed.ml_dsa_height = None;
    variants.push(changed);
    let mut changed = net.clone();
    changed.ml_dsa_height = Some(9);
    variants.push(changed);
    let mut changed = net.clone();
    changed.snova_height = None;
    variants.push(changed);
    let mut changed = net.clone();
    changed.snova_height = Some(13);
    variants.push(changed);
    let mut changed = net.clone();
    changed.conditions_height = 1;
    variants.push(changed);
    let mut changed = net.clone();
    changed.contracts_height = 1;
    variants.push(changed);
    for changed in variants {
        assert!(
            Chain::restore(changed, 1, &bytes).is_err(),
            "cached validation must not survive different transfer/signature activation rules"
        );
    }
}

#[test]
fn legacy_snapshot_and_none_versus_zero_require_replay() {
    let net = Network::regtest();
    let modern = Chain::new(net.clone(), 1).snapshot();
    // Legacy layout had the chain ID followed immediately by the entries.
    let mut legacy = net.chain_id.to_vec();
    legacy.extend_from_slice(&modern[8 + 32 + 32..]);
    assert!(Chain::restore(net.clone(), 1, &legacy).is_err());
    for scheme in 0..2 {
        let mut active = net.clone();
        if scheme == 0 {
            active.ml_dsa_height = Some(0);
        } else {
            active.snova_height = Some(0);
        }
        assert!(Chain::restore(active.clone(), 1, &modern).is_err());
        assert!(Chain::restore(net.clone(), 1, &Chain::new(active, 1).snapshot()).is_err());
    }
}
