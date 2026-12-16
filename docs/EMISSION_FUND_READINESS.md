# Emission and development fund readiness

Status: technical checks completed on 2026-12-16. Mainnet parameters and fund
custody are not approved by this document. Signature activation is deferred at
the owner's request; this change adds no signature rules or activation settings.

## Existing rules

The authority is [CHAIN.md §8](../CHAIN.md#8-emission), implemented in
`crates/consensus/src/pow.rs` and enforced by `Chain::connect`.

- Genesis issues zero coins. One RQT is 100,000,000 atoms.
- The first block subsidy is 4 RQT. Subsidies decrease using integer division,
  with a floor of 0.25 RQT per block.
- `S = 16,777,216 RQT` is the emission curve parameter, **not a hard supply cap**.
  The tail continues even after cumulative scheduled issuance exceeds S.
- At heights 1 through 2,097,152, inclusive, the coinbase must pay **at least**
  `floor(subsidy * 6 / 100)` atoms to the network's fund owner hash. The required
  amount is summed across all outputs to that hash; no fixed output position is
  required. It comes from the subsidy, not an additional mint.
- The template gives all transaction fees to the miner. Fees do not increase the
  required fund payment or the scheduled issuance.
- From height 2,097,153, there is no mandatory fund payment. Voluntary payments
  remain possible, subject to the same coinbase total limit.
- Both fund and miner coinbase outputs have the network's coinbase maturity.
- A miner may claim less than the allowed subsidy. Unclaimed value is not added
  to later rewards: `issued()` tracks the scheduled subsidy, not circulating
  supply. UTXO supply can therefore be lower. Reorganizations track the active
  branch, including undoing fund spends and removing orphaned coinbase outputs.

## Exact boundary amounts

These are integer projections of the current rule. They assume the rule is
unchanged throughout the window. Scheduled issuance is not a prediction of
circulating supply; mandatory fund totals exclude voluntary contributions.

| Height | Block subsidy (atoms) | Required fund payment (atoms) | Scheduled issuance after block (atoms) | Cumulative required fund (atoms) |
| --- | ---: | ---: | ---: | ---: |
| 1 | 400000000 | 24000000 | 400000000 | 24000000 |
| 2 | 399999904 | 23999994 | 799999904 | 47999994 |
| 2097151 | 242612365 | 14556741 | 660131828354005 | 39607908673485 |
| 2097152 | 242612307 | 14556738 | 660132070966312 | 39607923230223 |
| 2097153 | 242612249 | 0 | 660132313578561 | 39607923230223 |

At sunset: **6,601,320.70966312 RQT** scheduled issuance and
**396,079.23230223 RQT** cumulative mandatory fund payments. The end is defined by
height, not a calendar date. Integer rounding first permits the tail reward when
the previous scheduled issuance reaches 1,572,863,995,805,697 atoms; a chain's
actual step can cross this threshold.

## Verification

[Recorded results](test-results/2026-12-16-emission-fund/README.md).

The full real-height fund window is checked arithmetically against independently
calculated fixed vectors. Real block acceptance uses the existing short regtest
fund window (height 8), including a fork from height 6 to a replacement tip at
11. This is not a replay of two million mined public blocks or a production
rollout. No consensus implementation, public node or network parameters changed.

## Still required before mainnet

1. Owner approval of the percentage, duration and emission parameters for mainnet.
2. A mainnet fund owner hash/address and an agreed custody arrangement, spending
   authority, recovery procedure and public reporting policy. The existing test
   fund address is not a mainnet decision.
3. Bind these parameters to the mainnet profile/genesis and publish the reference
   values. Testnet and mainnet data, keys and balances must remain separate.
4. Independent review and qualification of the signed release on the intended
   platforms. These local checks do not replace the launch rehearsal.
