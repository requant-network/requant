# SNOVA-I-K v3.1

The MIT-licensed source files in this directory come from [PQCLAB-SNOVA/SNOVA at ebdd7e29f7cc2a4e5852304c8ea418c3416b1eda](https://github.com/PQCLAB-SNOVA/SNOVA/tree/ebdd7e29f7cc2a4e5852304c8ea418c3416b1eda/src).

ReQuant uses the SHAKE parameter set SNOVA-I-K. The verifier's temporary pair buffer follows the existing stack scratch policy so concurrent verifiers have separate memory. The optimized SHAKE source retains its buffer-clearing function when the build prefixes its name. The bridge initializes read-only tables once per backend and obtains signing randomness through Rust. The AVX-512 build uses the upstream eight-way SHAKE path for public-key expansion and keeps the AVX2 field implementation.
