# ReQuant R3 Linux amd64 build

Build and offline checks passed. Binaries are in `bin/`; hashes are in `SHA256SUMS`. Exact provenance, source commit/tree IDs, resource limits and runtime dependencies are in `manifest.json`.

Node source: `f1a3179bc9d30dac177c346e895ece6243046674` (tree `c33d5bdc6c2769d2f8ab2579d37b022bf75b2851`). Miner source: `273048fe625ea5b07237d7e31da8a0ad66a13996` (tree `effc0822cb6f067dea77bd26b00859c16d22bfd7`). Both exported with git archive; BLAKE3 C sources fetched from the version 1.8.5 paths specified by the miner's build.sh, with individual hashes recorded.

Rust 1.88.0 native ARM64 Docker cross build targeted x86_64-unknown-linux-gnu using Debian 12 GCC 12.2. Container limit: 2 CPUs, 3 GiB RAM, no additional swap, 256 PIDs, --init. Only this task's scratch directory was mounted. Node and wallet used cargo --locked --release; the miner used Release, CPU ON, all GPU backends OFF, CP_PROOF_FFI OFF, BUILD_TESTING OFF, two build jobs. This proof-FFI setting matches the previous Mac qualification build.

Offline verification used a separate read-only container with --network none, 1 CPU and 256 MiB: `requantd --version` printed `requantd/0.18.4`; `cppminer --help` returned 0 and showed CPU-only backends. Wallet was built but not invoked. No full test suite, node service or mining loop ran.

Runtime loader: `/lib64/ld-linux-x86-64.so.2`. Node needs libc and libgcc_s; miner additionally needs libstdc++, libgomp and libm. Highest required symbol versions: GLIBC 2.34, GLIBCXX 3.4.30, GOMP 4.5. The copied libraries under `check-runtime/` were used only for the local offline checks and are excluded from the delivery archive; use system libraries on the VPS.

Reproduction inputs: `source-export-commands.txt`, `container-command.txt`, `build-linux.sh`, `cross-toolchain.cmake`, `verify-linux.sh`. Logs include compiler/package versions, build output, offline output, BLAKE3 hashes and readelf dependency information.
