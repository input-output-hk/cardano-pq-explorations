/* Check the benchmark target against real Falcon-512 signatures.
 * Link this and bench_falcon_hash.c to LaZer's Falcon *_static.o objects.
 * The fixed PRNG seed is for reproducible testing only.
 */
#include <stdio.h>
#include "falcon.h"
#include "inner.h"

int bench_falcon_hash_to_point(uint16_t *, const uint8_t *, size_t,
                              const uint8_t *, size_t);

#define LOGN 9
#define REQUIRE(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "check failed at line %d: %s\n", __LINE__, #condition); \
        return 1; \
    } \
} while (0)

int main(void)
{
    uint8_t sk[FALCON_PRIVKEY_SIZE(LOGN)];
    uint8_t pk[FALCON_PUBKEY_SIZE(LOGN)];
    uint8_t sig[FALCON_SIG_COMPRESSED_MAXSIZE(LOGN)];
    uint8_t message[137];
    uint16_t target[512], public_key[512];
    int16_t s2[512];
    const size_t tmp_len = FALCON_TMPSIZE_SIGNDYN(LOGN);
    void *tmp = malloc(tmp_len);
    shake256_context rng;
    const char seed[] = "Falcon hash benchmark validation, test keys only";
    size_t checked = 0;

    REQUIRE(tmp != NULL);
    _Static_assert(FALCON_TMPSIZE_SIGNDYN(LOGN) >= FALCON_TMPSIZE_KEYGEN(LOGN),
                   "keygen workspace");
    _Static_assert(FALCON_TMPSIZE_SIGNDYN(LOGN) >= FALCON_TMPSIZE_VERIFY(LOGN),
                   "verify workspace");
    shake256_init_prng_from_seed(&rng, seed, sizeof seed - 1);
    for (unsigned key = 0; key < 10; key++) {
        REQUIRE(falcon_keygen_make(&rng, LOGN, sk, sizeof sk, pk, sizeof pk,
                                  tmp, tmp_len) == 0);
        REQUIRE(Zf(modq_decode)(public_key, LOGN, pk + 1, sizeof pk - 1)
                == sizeof pk - 1);
        Zf(to_ntt_monty)(public_key, LOGN);
        for (unsigned sample = 0; sample < 10; sample++) {
            const int format = sample % 2 ? FALCON_SIG_COMPRESSED
                                          : FALCON_SIG_PADDED;
            const size_t message_len = sample % 3 ? 32 : sizeof message;
            size_t sig_len = sizeof sig;
            shake256_extract(&rng, message, message_len);
            REQUIRE(falcon_sign_dyn(&rng, sig, &sig_len, format,
                sk, sizeof sk, message, message_len, tmp, tmp_len) == 0);
            REQUIRE(falcon_verify(sig, sig_len, format, pk, sizeof pk,
                message, message_len, tmp, tmp_len) == 0);
            REQUIRE(Zf(comp_decode)(s2, LOGN, sig + 41, sig_len - 41) > 0);
            REQUIRE(bench_falcon_hash_to_point(target, sig + 1, 40,
                message, message_len) == 0);
            REQUIRE(Zf(verify_raw)(target, s2, public_key, LOGN, tmp) == 1);

            message[0] ^= 1;
            REQUIRE(bench_falcon_hash_to_point(target, sig + 1, 40,
                message, message_len) == 0);
            REQUIRE(Zf(verify_raw)(target, s2, public_key, LOGN, tmp) == 0);
            REQUIRE(falcon_verify(sig, sig_len, format, pk, sizeof pk,
                message, message_len, tmp, tmp_len) == FALCON_ERR_BADSIG);
            message[0] ^= 1;

            sig[1] ^= 1;
            REQUIRE(bench_falcon_hash_to_point(target, sig + 1, 40,
                message, message_len) == 0);
            REQUIRE(Zf(verify_raw)(target, s2, public_key, LOGN, tmp) == 0);
            REQUIRE(falcon_verify(sig, sig_len, format, pk, sizeof pk,
                message, message_len, tmp, tmp_len) == FALCON_ERR_BADSIG);
            checked++;
        }
    }
    free(tmp);
    printf("{\"signatures\":%zu,\"helper_targets_verified\":%zu,"
           "\"changed_messages_rejected\":%zu,\"changed_salts_rejected\":%zu,"
           "\"public_api_agrees\":true}\n", checked, checked, checked, checked);
    return 0;
}
