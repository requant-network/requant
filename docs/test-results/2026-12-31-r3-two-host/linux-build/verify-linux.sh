#!/bin/bash
set -euxo pipefail
loader=/work/check-runtime/ld-linux-x86-64.so.2
libpath=/work/check-runtime
# Only informational CLI modes. No node, miner loop, RPC, keys, or network.
timeout 15 "$loader" --library-path "$libpath" /work/bin/requantd --version
timeout 15 "$loader" --library-path "$libpath" /work/bin/cppminer --help
