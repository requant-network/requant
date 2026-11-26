const SYMMETRIC_SYMBOLS: &[&str] = &[
    "shake128_init",
    "shake256_init",
    "shake_absorb",
    "shake_finalize",
    "shake_squeeze",
    "shake256",
    "snova_pk_expand",
    "snova_pk_expander",
    "snova_pk_expander_init",
    "snova_pk_expander_squeeze",
    "snova_pk_expander_goto",
    "snova_pk_expander_free",
    "snova_secure_clear",
];

fn build_snova(name: &str, opt: &str, flags: &[&str]) {
    let source = "vendor/snova";
    let mut build = cc::Build::new();
    build
        .include(source)
        .file("native/snova_bridge.c")
        .file(if opt == "0" { "vendor/snova/symmetric_ref.c" } else { "vendor/snova/symmetric.c" })
        .std("c11")
        .opt_level(3)
        .warnings(false)
        .define("SNOVA_v", "29")
        .define("SNOVA_o", "3")
        .define("SNOVA_q", "16")
        .define("SNOVA_l", "4")
        .define("SNOVA_r", "8")
        .define("SNOVA_m1", "5")
        .define("SNOVA_OPT", opt)
        .define("USE_GFNI", "0")
        .define("SNOVA_NAME", name)
        .define("RQ_SNOVA_BACKEND", name);
    for symbol in SYMMETRIC_SYMBOLS {
        build.define(symbol, format!("{name}_{symbol}").as_str());
    }
    for flag in flags {
        build.flag(flag);
    }
    build.compile(name);
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=native/snova_bridge.c");
    println!("cargo:rerun-if-changed=vendor/snova");
    println!("cargo:rustc-check-cfg=cfg(snova_simd)");

    build_snova("rqsn_ref", "0", &[]);
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("x86_64")
        && !cc::Build::new().get_compiler().is_like_msvc()
    {
        build_snova("rqsn_avx2", "20", &["-mavx2"]);
        build_snova("rqsn_avx512", "20", &["-mavx2", "-mavx512f", "-mavx512bw", "-mavx512dq", "-mavx512vl"]);
        println!("cargo:rustc-cfg=snova_simd");
    }
}
