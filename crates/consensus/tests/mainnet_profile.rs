//! Mainnet candidates can be inspected offline without enabling a public launch.
use requant_consensus::{
    address::{address, parse_address},
    block::genesis,
    params::{MainnetLaunch, Network, MAINNET_PENDING, TEST_DEV_FUND},
    u256::U256,
};

fn candidate() -> MainnetLaunch {
    MainnetLaunch {
        genesis_time: 1_800_000_000,
        genesis_target: U256::low_mask(229),
        dev_fund: [42; 32],
        wallet_coin_type: 777_777,
        seeds: &["seed-a.example:9333", "seed-b.example:9333"],
    }
}

#[test]
fn candidate_is_distinct_and_public_start_is_not_configured() {
    let main = candidate().network().unwrap();
    let test = Network::test();
    assert_eq!(Network::named("main").unwrap_err(), MAINNET_PENDING);
    assert_eq!(main.name, "main");
    assert_ne!(main.chain_id, test.chain_id);
    assert_ne!(genesis(&main).id(&main), genesis(&test).id(&test));
    assert_eq!(main.pow_limit, U256::low_mask(240));
    assert_eq!((main.p2p_port(), main.rpc_port()), (9333, 9334));
    assert_eq!((test.p2p_port(), test.rpc_port()), (19333, 19334));
    assert_eq!((main.conditions_height, main.contracts_height, main.relative_height), (0, 0, 0));
    assert_eq!((main.ml_dsa_height, main.snova_height), (None, None));
    let owner = [9; 32];
    assert!(address(&main, &owner).starts_with("rq1"));
    assert!(parse_address(&main, &address(&test, &owner)).is_err());
    assert!(parse_address(&test, &address(&main, &owner)).is_err());
}

#[test]
fn incomplete_or_test_parameters_cannot_be_a_mainnet_candidate() {
    let base = candidate();
    let mut bad = base;
    bad.genesis_time = 0;
    assert!(bad.network().is_err());
    bad = base;
    bad.genesis_target = U256::ZERO;
    assert!(bad.network().is_err());
    bad = base;
    bad.genesis_target = U256::low_mask(241);
    assert!(bad.network().is_err());
    for key in [[0; 32], TEST_DEV_FUND, Network::regtest().dev_fund] {
        bad = base;
        bad.dev_fund = key;
        assert!(bad.network().is_err());
    }
    for coin in [0, 1, 0x8000_0000, u32::MAX] {
        bad = base;
        bad.wallet_coin_type = coin;
        assert!(bad.network().is_err());
    }
    for seeds in [&[][..], &["seed.example:9333"][..], &["a:1", "a:1"][..], &["a:0", "b:9333"][..]] {
        bad = base;
        bad.seeds = seeds;
        assert!(bad.network().is_err());
    }
}
