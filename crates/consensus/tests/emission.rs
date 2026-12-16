//! Fixed monetary vectors and the real fund boundary; no public network or keys.
use requant_consensus::params::{Network, DEV_FUND_LAST, DEV_FUND_PERCENT};
use requant_consensus::pow::{dev_fund_share, reward, MAIN_EMISSION, TAIL_REWARD};

#[test]
fn monetary_constants_rounding_and_tail_boundary() {
    assert_eq!(MAIN_EMISSION, 1_677_721_600_000_000);
    assert_eq!(TAIL_REWARD, 25_000_000);
    assert_eq!(DEV_FUND_PERCENT, 6);
    assert_eq!(DEV_FUND_LAST, 2_097_152);
    let net = Network::test();
    assert_eq!(net.dev_fund_last, DEV_FUND_LAST);
    assert_eq!(reward(0), 400_000_000);
    assert_eq!(reward(400_000_000), 399_999_904);
    assert_eq!(dev_fund_share(&net, 2, 399_999_904), 23_999_994);
    for h in [1, 2_097_151, 2_097_152] {
        assert_eq!(dev_fund_share(&net, h, 242_612_307), 14_556_738);
    }
    for h in [0, 2_097_153, u64::MAX] {
        assert_eq!(dev_fund_share(&net, h, 242_612_307), 0);
    }
    // Integer division makes the floor begin before S - (TAIL << 22).
    assert_eq!(reward(1_572_863_995_805_696), 25_000_001);
    assert_eq!(reward(1_572_863_995_805_697), 25_000_000);
    for issued in [MAIN_EMISSION - 1, MAIN_EMISSION, MAIN_EMISSION + 1, u64::MAX] {
        assert_eq!(reward(issued), 25_000_000, "S is not a hard supply cap");
    }
}

#[test]
fn full_fund_window_matches_independent_integer_projection() {
    let net = Network::test();
    let mut issued = 0;
    let mut fund = 0;
    // Expected vectors were independently calculated from CHAIN.md §8 using
    // Python arbitrary-precision integers and division, not the Rust functions.
    let vectors = [
        (1, 400_000_000, 24_000_000, 400_000_000, 24_000_000),
        (2, 399_999_904, 23_999_994, 799_999_904, 47_999_994),
        (2_097_151, 242_612_365, 14_556_741, 660_131_828_354_005, 39_607_908_673_485),
        (2_097_152, 242_612_307, 14_556_738, 660_132_070_966_312, 39_607_923_230_223),
        (2_097_153, 242_612_249, 0, 660_132_313_578_561, 39_607_923_230_223),
    ];
    let mut next = 0;
    for h in 1..=2_097_153 {
        let subsidy = reward(issued);
        let due = dev_fund_share(&net, h, subsidy);
        issued += subsidy;
        fund += due;
        if h == vectors[next].0 {
            assert_eq!((h, subsidy, due, issued, fund), vectors[next]);
            next += 1;
            if next == vectors.len() {
                break;
            }
        }
    }
    assert_eq!(next, vectors.len());
}
