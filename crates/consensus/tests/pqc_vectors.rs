use ml_dsa::{ExpandedSigningKey, Keypair, MlDsa44, Signature, SigningKey, VerifyingKey};

fn bytes(line: &str) -> Vec<u8> {
    hex::decode(line).unwrap()
}

#[test]
#[ignore = "requires PQC_ACVP_TSV prepared from the pinned NIST files"]
#[allow(deprecated)] // ACVP sigGen supplies an expanded key.
fn nist_ml_dsa_44() {
    let vectors = std::fs::read_to_string(std::env::var_os("PQC_ACVP_TSV").unwrap()).unwrap();
    let mut counts = [0; 4];
    for line in vectors.lines() {
        let fields: Vec<_> = line.split('\t').collect();
        match fields.as_slice() {
            ["key", id, seed, pk, sk] => {
                let key = SigningKey::<MlDsa44>::from_seed(&bytes(seed).as_slice().try_into().unwrap());
                assert_eq!(&key.verifying_key().encode()[..], bytes(pk), "keyGen {id} public");
                assert_eq!(&key.expanded_key().to_expanded()[..], bytes(sk), "keyGen {id} private");
                counts[0] += 1;
            }
            ["sign", id, sk, message, context, signature] => {
                let key = ExpandedSigningKey::<MlDsa44>::from_expanded(&bytes(sk).as_slice().try_into().unwrap());
                let sig = key.sign_deterministic(&bytes(message), &bytes(context)).unwrap();
                assert_eq!(&sig.encode()[..], bytes(signature), "sigGen {id}");
                counts[1] += 1;
            }
            ["verify", id, pk, message, context, sig, result] => {
                let pk = VerifyingKey::<MlDsa44>::decode(&bytes(pk).as_slice().try_into().unwrap());
                let signature = Signature::<MlDsa44>::decode(&bytes(sig).as_slice().try_into().unwrap());
                let passed = signature
                    .is_some_and(|signature| pk.verify_with_context(&bytes(message), &bytes(context), &signature));
                assert_eq!(passed, *result == "true", "sigVer {id}");
                counts[if passed { 2 } else { 3 }] += 1;
            }
            _ => panic!("unrecognized ACVP fixture"),
        }
    }
    assert!(counts.iter().all(|&count| count > 0));
    println!(
        "NIST ACVP keyGen={} sigGen={} sigVer_valid={} sigVer_invalid={}",
        counts[0], counts[1], counts[2], counts[3]
    );
}
