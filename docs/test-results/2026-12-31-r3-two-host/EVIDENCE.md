# Evidence layout and privacy normalization

`evidence/attempt-1/` preserves the pre-launch missing-library failure, with
explicit evidence that no node/miner started and the temporary directory was
later removed. `evidence/attempt-2/` contains the successful qualification.

- `local/results.json`: 29 passing checks, frozen commit, phases, mining
  contributions, executable identities and clean control exit.
- `local/*-sync.json`, `local/*-rejoin.json`, `local/partitioned-forks.json` and
  `local/new-*-block-relay.json`: complete active-chain, audit and reward states.
- `local/local-worker-results.json`, `local/remote-worker-results.json` and
  per-host `resource-samples.json`: commands, owned PIDs, resource measurements
  and exit status. The remote worker's own final file is also retained under
  `retained-vps/output/`.
- `local/vps-backup-manifest.json`: SHA256 inventory of the stopped backup.
- `service-properties.txt`, `live-listeners.json`, `mac-live-listeners.json`,
  runtime records and cleanup records: coordinator observations outside the
  harness.
- `evidence/server-preservation.json`: before/after preservation result for
  existing VPS services and containers.
- `evidence/process-logs.tar.gz`: 19 normalized node, miner and control logs.
  No disposable chain state, binaries or wallet material is included.

Published copies replace SSH destinations, the identity-file path, hostnames,
the home directory and private run roots/service names with stable labels.
Block hashes, executable/runtime hashes, numeric loopback endpoints, resource
measurements, process IDs and exit codes are unchanged. The archive uses the
same replacements. These are privacy-normalized evidence copies, not a claim
that published bytes equal the private originals.

`evidence-sha256.json` hashes every published evidence file and the log archive.
The exact private source paths, raw hashes, replacements and normalized hashes
are retained in the coordinator's private evidence index. Build provenance in
`linux-build/` has its own file-hash manifest. The frozen harness/protocol files
remain unchanged after qualification.
