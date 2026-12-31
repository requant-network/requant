#!/bin/bash
set -euxo pipefail
export DEBIAN_FRONTEND=noninteractive
export CARGO_BUILD_JOBS=2
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc
export CC_x86_64_unknown_linux_gnu=x86_64-linux-gnu-gcc
export CXX_x86_64_unknown_linux_gnu=x86_64-linux-gnu-g++
export AR_x86_64_unknown_linux_gnu=x86_64-linux-gnu-ar
export CARGO_TARGET_DIR=/work/node-target
apt-get update
apt-get install -y --no-install-recommends gcc-x86-64-linux-gnu g++-x86-64-linux-gnu cmake file
rustup toolchain install 1.88.0 --profile minimal --no-self-update
rustup target add x86_64-unknown-linux-gnu --toolchain 1.88.0
rustc +1.88.0 --version --verbose
cargo +1.88.0 --version
x86_64-linux-gnu-gcc --version
cmake --version
cat /etc/os-release
sha256sum /work/src/requant/Cargo.lock > /work/logs/lock-sha256.txt
cargo +1.88.0 build --manifest-path /work/src/requant/Cargo.toml --locked --release --target x86_64-unknown-linux-gnu --bin requantd --bin requant-wallet
cp /work/node-target/x86_64-unknown-linux-gnu/release/requantd /work/bin/requantd
cp /work/node-target/x86_64-unknown-linux-gnu/release/requant-wallet /work/bin/requant-wallet
mkdir -p /work/src/CPPminer/third_party/blake3
for f in blake3.c blake3.h blake3_dispatch.c blake3_portable.c blake3_impl.h blake3_sse2.c blake3_sse41.c blake3_avx2.c blake3_avx512.c blake3_neon.c; do
  curl -fSL --retry 3 --connect-timeout 20 --max-time 120 -o "/work/src/CPPminer/third_party/blake3/$f" "https://raw.githubusercontent.com/BLAKE3-team/BLAKE3/1.8.5/c/$f"
done
sha256sum /work/src/CPPminer/third_party/blake3/* > /work/logs/blake3-sha256.txt
cmake -S /work/src/CPPminer -B /work/miner-build -DCMAKE_TOOLCHAIN_FILE=/work/cross-toolchain.cmake -DCMAKE_BUILD_TYPE=Release -DBUILD_TESTING=OFF -DCP_ENABLE_CPU=ON -DCP_ENABLE_CUDA=OFF -DCP_ENABLE_OPENCL=OFF -DCP_ENABLE_ONEDNN=OFF -DCP_ENABLE_WGPU=OFF -DCP_ENABLE_CUBLAS=OFF -DCP_ENABLE_ESIMD=OFF -DCP_PROOF_FFI=OFF
cmake --build /work/miner-build --parallel 2 --target cppminer
cp /work/miner-build/cppminer /work/bin/cppminer
file /work/bin/*
sha256sum /work/bin/* > /work/SHA256SUMS
for f in /work/bin/*; do
  x86_64-linux-gnu-readelf -d "$f"
  x86_64-linux-gnu-readelf --version-info "$f"
done > /work/logs/runtime-dependencies.txt
printf 'success\n' > /work/build-result.txt
