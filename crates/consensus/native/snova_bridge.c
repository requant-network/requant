#include <stdint.h>

#if SNOVA_OPT == 0
#include "snova_ref.c"
#else
#include "snova_avx2_16.c"
#endif

#define JOIN_(prefix, name) prefix##_##name
#define JOIN(prefix, name) JOIN_(prefix, name)
#define RQ(name) JOIN(RQ_SNOVA_BACKEND, name)

_Static_assert(BYTES_PK == 376 && BYTES_SK == 96 && BYTES_SIGNATURE == 528, "SNOVA-I-K wire format");
_Static_assert(SEED_LENGTH_PUBLIC + SEED_LENGTH_PRIVATE == 48 && BYTES_SALT == 16, "SNOVA-I-K entropy format");

void RQ(init)(void) {
#if SNOVA_OPT == 0
    snova_init();
#else
    rct_init();
#endif
}

#if SNOVA_OPT == 0
int RQ(keypair)(uint8_t *pk, uint8_t *sk, const uint8_t *seed) {
    return SNOVA_NAMESPACE(genkeys)(pk, sk, seed);
}

int RQ(sign)(const uint8_t *sk, uint8_t *sig, const uint8_t *message, const uint8_t *salt) {
    expanded_SK expanded;
    int result = SNOVA_NAMESPACE(sk_expand)(&expanded, sk);
    if (!result) {
        uint8_t digest[BYTES_DIGEST];
        shake256(digest, sizeof(digest), message, 32);
        result = SNOVA_NAMESPACE(sign)(&expanded, sig, digest, sizeof(digest), salt);
    }
    snova_secure_clear(&expanded, sizeof(expanded));
    return result;
}
#endif

int RQ(verify)(const uint8_t *pk, const uint8_t *sig, const uint8_t *message) {
    expanded_PK expanded;
    if (SNOVA_NAMESPACE(pk_expand)(&expanded, pk)) {
        return -1;
    }
    uint8_t digest[BYTES_DIGEST];
    shake256(digest, sizeof(digest), message, 32);
    return SNOVA_NAMESPACE(verify)(&expanded, sig, digest, sizeof(digest));
}
