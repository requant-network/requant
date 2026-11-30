# Requant test network

Running since **2026-10-09 17:34 UTC** (genesis time of the `test` network). Coins on it have no value; the
chain may be reset when the rules change (a reset changes the genesis time in `crates/consensus/src/params.rs`).

| | |
|---|---|
| Work function | TNet v1 (`SPEC.md`): `n = 8192, B = 65536, L = 8, w = 256` |
| Block time | 60 s, ASERT (half-life 2 h), starting target `2^229 - 1`; from height 8020 each block steps from its parent's target, a stall counts at most 2 h and the target is never easier than the starting one (`CHAIN.md` §7.2, node 0.18.0) |
| P2P port | 19333 |
| Seed nodes | `193.187.93.29:19333`, `193.32.188.248:19333`, `142.252.220.9:19333`, `173.212.200.253:19333` |
| Website and docs | https://requant.network |
| Explorer | https://requant.network/explorer; the reference node's own explorer and public API: http://pool.requant.network:19380/ |
| Mining pool | `pool.requant.network:19340` (1% fee, PPLNS, payouts from 1 RQT; stats at https://requant.network/explorer/pool) |
| Faucet | https://requant.network/faucet (10 RQT a day per address); top it up at `trq1q8pqnx3uqer6jcxszen4tg3hylh5q645ae23yvra62a2nu98slqaqvvyume` |
| Node | `requantd` for Linux and Windows: [releases](https://github.com/requant-network/requant/releases/latest) |
| Wallets | [Web Wallet](https://requant.network/wallet/), desktop, Android and extension apps ([wallets](https://requant.network/docs/wallet)); `requant-wallet` 0.10.0 for Linux, Windows and Android: [wallet release](https://github.com/requant-network/requant/releases/tag/wallet-v0.10.0) |
| Miner | CPPminer `--algo tnet` (NVIDIA CUDA; AMD and Intel with `--backend opencl`; Android phones on the CPU): [releases](https://github.com/danifest751/CPPminer/releases/latest) |
| Development fund | `trq1qvfkg4mygtgkcthzsnjdpgqdujda8vm92cg62vas08aylluhf5gqsezeems` (6%, `CHAIN.md` §8) |

## Run a node

With the downloaded binary (or `cargo build --release` and `target/release/requantd`):

```sh
requantd --network test --datadir ~/requant-test --auto-update \
  --connect 193.187.93.29:19333 --connect 193.32.188.248:19333 --connect 142.252.220.9:19333 \
  --connect 173.212.200.253:19333
curl -s -X POST 127.0.0.1:19334 -d '{"method":"getinfo","params":[]}'
```

The node keeps the TNet weights of the current epoch (512 MiB) in a file under its data directory and
reads them through the operating system's cache, so its own memory stays small (a few MB; the cache is
given back when other programs need it). A block is verified in about 0.1 s. JSON-RPC listens on
`127.0.0.1:19334` only.

**RPC.** JSON-RPC 2.0 (`"jsonrpc": "2.0"`, an `id`, batches of up to 100, notifications without an `id`,
standard error codes); requests without `"jsonrpc"` are answered in the older `{"result", "error"}` form,
which miners and older tools use. Parameters are positional. Methods: `getinfo`, `getnetworkinfo`,
`getpeerinfo`, `addpeer`, `getblock` and `getblockheader` (a height or an id), `getblockhash`,
`getchaintips`, `gettx`, `decodetx`, `sendtx`, `sendpackage`, `getrawmempool [verbose]`, `getmempoolinfo`,
`estimatefee [blocks]` (atoms per byte to get in within that many blocks of the pool's queue),
`utxos`, `getbalance`, `history` (by key hash), `validateaddress`, `getwork payee [longpollid]` (with the
`longpollid` of the last work it waits up to 60 s for the next block), `submitwork`, `auditsupply`,
`getevents`, `getrelease`, `submitrelease`, `stop` (from localhost only). With `--rpc-cookie` the node
writes a random token to `<datadir>/test/.cookie` at start and requires it (`Authorization: Bearer`);
the wallet takes the file with `--rpc-cookie FILE`. `--rpc-token-file` sets a fixed token.

```sh
curl -s 127.0.0.1:19334 -d '{"jsonrpc":"2.0","id":1,"method":"estimatefee","params":[3]}'
curl -s 127.0.0.1:19334 -d '[{"jsonrpc":"2.0","id":1,"method":"getblockhash","params":[0]},
                              {"jsonrpc":"2.0","id":2,"method":"getmempoolinfo"}]'
```

**Updates.** Releases are signed with the Requant release key, built into the node. Nodes pass the newest
signed release to each other; `getinfo` shows `update_available` and the log says so. Started with
`--auto-update`, a node installs it by itself: at a random moment within 30 minutes it downloads its
platform's binary from the GitHub release, checks the signed SHA-256 and the version the binary reports,
replaces its executable and exits for its service (systemd, or the loop in `start-node.bat`) to start the
new one. It never installs a version older than its own. Without the flag nothing is downloaded.

## Test coins

The faucet at http://193.187.93.29:19380/faucet sends 10 RQT to a test-network address, once a day per
address. A node runs one with `--faucet-key FILE` (an unencrypted key; `--faucet-amount`, `--faucet-daily`).

## Wallet

The wallet talks to a node's RPC (`--rpc HOST:PORT`, default `127.0.0.1:19334`), or without a node of
one's own to a node's public API: `--api http://193.187.93.29:19380` (see below). The test network is the
default (`--network regtest` for local tests).

A wallet is one file with many addresses, all restored from one 24-word backup phrase (BIP 39; keys by
SLIP-0010 for ed25519 at `m/44'/1'/0'/chain'/index'`). The phrase is encrypted in the file under a
passphrase (Argon2id, XChaCha20-Poly1305); the addresses are not, so looking needs no passphrase and
spending does.

```sh
requant-wallet create my.wallet               # asks a passphrase; shows the backup phrase once and the address
requant-wallet address my.wallet              # the current receive address and its key hash (for --payee)
requant-wallet newaddress my.wallet           # a fresh address (one per payer keeps payments apart)
requant-wallet newaddress my.wallet --count 1000 --out deposits.txt   # a service's deposit list, one per line
requant-wallet addresses my.wallet            # the addresses handed out, with their coins
requant-wallet balance my.wallet              # the whole wallet; an address or a key file works too
requant-wallet history my.wallet 20           # moves between the wallet's own addresses net out to the fee
requant-wallet coins my.wallet                # unspent outputs
requant-wallet tx <txid>
requant-wallet send my.wallet <address> 1.5   # shows amount, change and fee, asks before sending
requant-wallet send my.wallet <addr1> 1 <addr2> 0.25   # several recipients in one transaction
requant-wallet send my.wallet <address> all   # everything spendable, minus the fee
requant-wallet consolidate my.wallet          # merge many small coins (e.g. pool payouts) into one
requant-wallet phrase my.wallet               # show the backup phrase again
requant-wallet encrypt my.wallet              # change the passphrase
requant-wallet restore new.wallet             # from the phrase; asks a node which addresses were used
```

**Spending conditions** (CHAIN.md §4.1–4.2): describe a condition, lock coins with an ordinary `send` to
its address, spend them along one path. The wallet sets the time locks the path needs.

```sh
requant-wallet secret                                          # a 32-byte secret and its sha256
requant-wallet pubkey my.wallet                                # public key of the current address
requant-wallet condition htlc <sha256> <claim addr> <refund addr> <timeout height> --out htlc.json
requant-wallet condition multi2 <pubkey A> <pubkey B> --out m2.json
requant-wallet condition delayed <owner addr> <revoke addr> <delay blocks> --out d.json
requant-wallet send my.wallet <condition address> 1            # lock 1 RQT under it
requant-wallet spend-condition my.wallet htlc.json claim <to> --preimage <secret>
requant-wallet spend-condition my.wallet htlc.json refund <to>   # from the timeout height
requant-wallet spend-condition a.wallet m2.json both <to> --out part.json   # first signature
requant-wallet cosign b.wallet part.json                       # second signature, then sends
```

`--anyone-can-pay` signs only the input and the outputs, so others may add inputs later.
Change goes to a new change address each time. A restore scans each chain until 20 unused addresses in a
row; `--no-scan` restores without a node (the other addresses come back with a later restore).
A deposit list handed out at once has long runs of unused addresses that a scan would stop in:
`restore new.wallet --count 1000` hands out at least that many receive addresses (keep the count with the
phrase).

**Offline signing** keeps the phrase on a machine without network. The online machine needs only a
watch-only copy:

```sh
requant-wallet watchonly my.wallet watch.wallet                      # on the offline machine; copy watch.wallet over
requant-wallet prepare watch.wallet <address> 1.5 --out pay.json     # online: no passphrase, nothing secret
requant-wallet sign my.wallet pay.json --out pay.signed              # offline: shows and checks the payment
requant-wallet broadcast pay.signed                                  # online
```

`pay.json` carries the transactions that created the coins it spends: signatures do not cover the coins'
values, so the signer reads them from those transactions (checked by txid) rather than trusting the
online machine about the fee, and refuses a payment whose coins or change are not its own.

**Single keys** (the older format) still work: `keygen my.key`, `encrypt my.key`, `address my.key`, and
`balance`, `history`, `coins`, `send`, `consolidate` with a key file in place of the wallet.

The fee follows the transaction's size, at least 1000 atoms: `--fee-rate` takes atoms per byte or `fast`,
`normal` (the default) or `slow`, the node's `estimatefee` for the next 1, 3 or 10 blocks (5 atoms per byte
with a node that has no estimate). A
transaction takes at most 600 inputs; with more coins, `send ... all` and `consolidate` handle the first
600, so run them again. `--yes` skips the question (scripts).

## Public API

A node with an explorer (`--explorer ADDR`) also answers JSON under `/api/` on that port, open to any
origin and rate-limited per client address (a burst of 120 requests, then 20 a second; 429 beyond):

| Request | Answer |
|---|---|
| `GET /api/info` | network, height, tip, version, pool size, fee rate for 3 blocks |
| `GET /api/fee?blocks=N` | the fee rate (atoms per byte) to get in within N blocks |
| `GET /api/block/<height or id>` | header fields, confirmations, txids |
| `GET /api/tx/<txid>` | inputs (with the values and owners they spend), outputs, fee, height |
| `GET /api/address/<address or key hash>/balance` | confirmed, unconfirmed, immature atoms |
| `GET /api/address/<...>/utxos`, `/history?limit=N` | spendable coins; transactions, newest first |
| `GET /api/utxos?owners=K1,K2,...`, `/api/history?owners=...&limit=N` | up to 200 owners at once, entries name their `owner` |
| `POST /api/tx` (body: hex, or `{"hex": ...}`) | relays a signed transaction: `{"txid": ...}` |
| `POST /api/package` (`{"hex": [parent, ..., child]}`) | relays a transaction with unconfirmed parents that may pay below the minimum fee on their own: `{"txids": [...]}` |

```sh
curl -s http://193.187.93.29:19380/api/info
curl -s http://193.187.93.29:19380/api/address/trq1q8pqnx3uqer6jcxszen4tg3hylh5q645ae23yvra62a2nu98slqaqvvyume/balance
```

The answers are that node's view: a wallet using it trusts it for balances and history (it cannot spend:
keys never leave the wallet), and the node learns which addresses are asked about.

## Get the miner

The miner is **CPPminer** (`--algo tnet`), released at
[danifest751/CPPminer](https://github.com/danifest751/CPPminer/releases/latest): `cppminer-win64-cuda.zip` for Windows, `cppminer-linux-x64-cuda.tar.gz`
for Linux, `cppminer-android-arm64.tar.gz` for phones. On a computer it needs a current GPU driver: NVIDIA from
Turing / RTX 20xx on, or AMD and Intel with `--backend opencl`. Check the device with
`cppminer --algo tnet --selftest`. Source and build notes: `docs/tnet.md` in that repository.

A phone mines on its CPU, one file with no libraries beside it, and needs Android 8 or newer on arm64. So far it has only
been run from `adb shell`. It gets hot and drains the battery, so keep it on a charger; a VPN on the phone also carries the
miner's traffic and can cut it off from the pool. See
[the release notes](https://github.com/danifest751/CPPminer/releases/tag/v0.5-fork.13).

## Mine in the pool (no node needed)

```sh
cppminer --algo tnet --rpc 193.187.93.29:19340 --payee <key hash from requant-wallet> --worker rig1
```

`--worker` names the device in the pool's statistics (several devices can share one address). Shares are
credited PPLNS, rewards after 100 confirmations, paid automatically from 1 RQT.

## Mine solo (NVIDIA GPU)

Run a node as above, then:

```sh
cppminer --algo tnet --rpc 127.0.0.1:19334 --payee <key hash from requant-wallet>
```

With CPPminer v0.5-fork.12: a CMP 50HX (Turing) does about 4.2 M tickets/s, an RTX 3090 about 5.3 M sustained,
an Intel Arc A380 0.88 M and an integrated Radeon 780M 0.14 M. With v0.5-fork.13 a CMP 50HX in the pool does the same 4.2 M,
and phones on their CPU much less: a POCO F7 Ultra (Snapdragon 8 Elite) 0.045-0.06 M, a POCO X3 Pro (Snapdragon 860)
0.007-0.013 M.

## Known limits of this version

Spending conditions and time locks (CHAIN.md §4.1) are active from height 1400; nodes older than 0.15.0
reject blocks that use them. Revocable outputs, revocable HTLCs and anyone-can-pay signatures (§4.2)
are active from height **4700**: nodes older than 0.16.0 leave the network at the first block that uses
them, so upgrade before then. RPC `conditionaddress` gives the address of any condition; the wallet
locks and spends them (below). One-way channels use these templates ([PAYMENT_CHANNELS.md](PAYMENT_CHANNELS.md)).
From node 0.17.0 a transaction that pays no fee is relayed together with a child that pays for both
(RPC `sendpackage`, `POST /api/package`).
Upgrading nodes: `deploy/README.md`.

## Local ML-DSA qualification

The `pqc-lab` profile runs a separate chain with laboratory balances
and a distinct address prefix. Start it with an explicit data directory.
P2P defaults to loopback port 19554 and RPC to loopback port 19555.
Connect only to numeric loopback peers. On another host, a private
loopback forward can connect two explicitly selected instances.

    requantd --network pqc-lab --datadir ./pqc-check

Create an encrypted ML-DSA key file with
`requant-wallet --network pqc-lab pqc-keygen file`. Keep an offline copy
of the ciphertext and its passphrase. The `pqc-address file` command
recovers the original address from that file. Fund the address with an
ordinary Ed25519 lab wallet. Use `pqc-send file ADDRESS AMOUNT` on the
same lab network to spend that output through native RPC. The ordinary
wallet commands and their Ed25519 backup phrases keep their original
format.

The testnet activation height is currently unset. The `getinfo` RPC and
`/api/info` show it as `ml_dsa_activation_height: null` and report
`ml_dsa_active: false`. Mempool and block validation enforce the same
height rule. A network release needs an agreed activation height and
a coordinated node, pool and wallet upgrade.

SQIsign v3 was also evaluated on Ryzen as a separate Level I candidate.
The NIST API test, self-test and all 100 known-answer vectors passed.
The public key and detached signature occupied 83 and 200 bytes.
In a separate run, signing 64 distinct 32-byte messages averaged
28.44 ms per signature. Five passes over the signatures had a median
of 3.43 ms per verification on one CPU core. A changed message and a
changed signature both failed verification. An ML-DSA-44 reference run
on the same core took about 0.156 ms to decode and validate a signed
transfer. The measurement scopes differ. SQIsign was measured through
the signature API and used no Requant transaction or block format.
[Official SQIsign v3 specification](https://sqisign.org/spec/sqisign-20260901.pdf).

## Local SNOVA-I-K qualification

Start a node with a dedicated directory, then create an encrypted SNOVA-I-K
key file. The profile has its own chain ID, loopback P2P port 19654, loopback
RPC port 19655 and `rqsl` addresses.

    requantd --network snova-lab --datadir ./snova-check --threads 4
    requant-wallet --network snova-lab pqc-keygen snova.key
    requant-wallet --network snova-lab pqc-address snova.key

Fund the address with laboratory RQT. To spend it, run
`requant-wallet --network snova-lab pqc-send snova.key ADDRESS AMOUNT`.
Keep the encrypted backup and its passphrase. SNOVA-I-K v3.1 uses
a 376-byte public key and a 528-byte signature. It is a
[NIST round 3 candidate](https://csrc.nist.gov/projects/pqc-dig-sig/round-3-additional-signatures).
SNOVA-I-K is active from genesis on `snova-lab`. The testnet activation
height is unset. The `getinfo` RPC and `/api/info` report
`snova_activation_height: null` and `snova_active: false` on testnet.
Mempool and block validation enforce the configured height. An activation
release needs an agreed height and coordinated node, pool and wallet upgrades.

The node divides the block's input signature checks among its configured
workers, up to 12 for large blocks. For builds with x86-64 SIMD support,
the node selects AVX-512 or AVX2 when the CPU and operating system support
the required features. The portable path is available on other builds.
The AVX-512 path uses eight-way SHAKE for key expansion and AVX2 field
arithmetic. RPC `getinfo` reports the selected path in `snova_backend`.
