/* Padded Falcon latency benchmark, adapted from
 * ../lazer-falcon-aggregation/bench_falcon_single.c.
 * Compile with -DLOGN=9 or 10 and the Falcon reference implementation.
 * Output is JSON Lines; no private keys or signatures are printed.
 */
#define _POSIX_C_SOURCE 200809L
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include "falcon.h"

#ifndef LOGN
#define LOGN 9
#endif
#define KEYS 100
#define SAMPLES 1000
#define ROUNDS 10
#define VERIFY_REPEATS 10
#define MESSAGE_BYTES 32

struct keypair {
    unsigned char sk[FALCON_PRIVKEY_SIZE(LOGN)];
    unsigned char pk[FALCON_PUBKEY_SIZE(LOGN)];
};
struct sample {
    unsigned char message[MESSAGE_BYTES];
    unsigned char sig[FALCON_SIG_PADDED_SIZE(LOGN)];
    size_t sig_len;
};

static void require_ok(int result, const char *operation)
{
    if (result != 0) {
        fprintf(stderr, "%s failed: %d\n", operation, result);
        exit(EXIT_FAILURE);
    }
}

static uint64_t now_ns(void)
{
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC_RAW, &t) != 0) {
        perror("clock_gettime");
        exit(EXIT_FAILURE);
    }
    return (uint64_t)t.tv_sec * UINT64_C(1000000000) + (uint64_t)t.tv_nsec;
}

static void sign_samples(shake256_context *rng, struct keypair *keys,
                         struct sample *samples, void *tmp, size_t tmp_len)
{
    for (size_t i = 0; i < SAMPLES; i++) {
        struct sample *s = &samples[i];
        s->sig_len = sizeof s->sig;
        require_ok(falcon_sign_dyn(rng, s->sig, &s->sig_len,
            FALCON_SIG_PADDED, keys[i % KEYS].sk,
            sizeof keys[i % KEYS].sk, s->message, sizeof s->message,
            tmp, tmp_len), "sign");
    }
}

static void verify_samples(struct keypair *keys, struct sample *samples,
                           void *tmp, size_t tmp_len, size_t repeats)
{
    for (size_t r = 0; r < repeats; r++) {
        for (size_t i = 0; i < SAMPLES; i++) {
            struct sample *s = &samples[i];
            require_ok(falcon_verify(s->sig, s->sig_len,
                FALCON_SIG_PADDED, keys[i % KEYS].pk,
                sizeof keys[i % KEYS].pk, s->message, sizeof s->message,
                tmp, tmp_len), "verify");
        }
    }
}

int main(void)
{
    /* The dynamic-signing workspace is the largest of these three. */
    const size_t tmp_len = FALCON_TMPSIZE_SIGNDYN(LOGN);
    _Static_assert(FALCON_TMPSIZE_SIGNDYN(LOGN) >= FALCON_TMPSIZE_KEYGEN(LOGN),
                   "keygen workspace");
    _Static_assert(FALCON_TMPSIZE_SIGNDYN(LOGN) >= FALCON_TMPSIZE_VERIFY(LOGN),
                   "verify workspace");
    struct keypair *keys = calloc(KEYS, sizeof *keys);
    struct sample *samples = calloc(SAMPLES, sizeof *samples);
    void *tmp = malloc(tmp_len);
    if (!keys || !samples || !tmp) {
        fprintf(stderr, "allocation failed\n");
        return EXIT_FAILURE;
    }
    shake256_context rng, message_rng;
    require_ok(shake256_init_prng_from_system(&rng), "signing PRNG seed");
    require_ok(shake256_init_prng_from_system(&message_rng), "message PRNG seed");
    printf("{\"type\":\"settings\",\"scheme\":\"Falcon-%u\","
           "\"format\":\"padded\",\"sign_api\":\"falcon_sign_dyn\","
           "\"verification_key_bytes\":%zu,\"signature_bytes\":%zu,"
           "\"message_bytes\":%d,\"keys\":%d,\"rounds\":%d,"
           "\"signatures_per_round\":%d,\"verifications_per_round\":%d,"
           "\"warmup_signatures\":%d,\"warmup_verifications\":%d,"
           "\"clock\":\"CLOCK_MONOTONIC_RAW\"}\n",
           1u << LOGN, sizeof keys[0].pk, sizeof samples[0].sig, MESSAGE_BYTES, KEYS, ROUNDS, SAMPLES, SAMPLES * VERIFY_REPEATS,
           SAMPLES, SAMPLES);

    uint64_t start = now_ns();
    for (size_t i = 0; i < KEYS; i++) {
        require_ok(falcon_keygen_make(&rng, LOGN,
            keys[i].sk, sizeof keys[i].sk, keys[i].pk, sizeof keys[i].pk,
            tmp, tmp_len), "keygen");
    }
    uint64_t keygen_ns = now_ns() - start;
    printf("{\"type\":\"keygen\",\"operations\":%d,\"total_ns\":%llu,"
           "\"mean_us\":%.6f}\n", KEYS, (unsigned long long)keygen_ns,
           (double)keygen_ns / KEYS / 1000.0);
    for (size_t i = 0; i < SAMPLES; i++) {
        shake256_extract(&message_rng, samples[i].message, MESSAGE_BYTES);
    }
    sign_samples(&rng, keys, samples, tmp, tmp_len);
    verify_samples(keys, samples, tmp, tmp_len, 1);

    for (size_t round = 0; round < ROUNDS; round++) {
        /* Input preparation is outside the measured API loops. */
        for (size_t i = 0; i < SAMPLES; i++) {
            shake256_extract(&message_rng, samples[i].message, MESSAGE_BYTES);
        }
        start = now_ns();
        sign_samples(&rng, keys, samples, tmp, tmp_len);
        uint64_t sign_ns = now_ns() - start;
        start = now_ns();
        verify_samples(keys, samples, tmp, tmp_len, VERIFY_REPEATS);
        uint64_t verify_ns = now_ns() - start;

        size_t min_bytes = sizeof samples[0].sig, max_bytes = 0, sum_bytes = 0;
        for (size_t i = 0; i < SAMPLES; i++) {
            struct sample *s = &samples[i];
            if (s->sig_len < min_bytes) min_bytes = s->sig_len;
            if (s->sig_len > max_bytes) max_bytes = s->sig_len;
            sum_bytes += s->sig_len;
            /* Correctness control, excluded from verification timing. */
            s->message[0] ^= 1;
            int result = falcon_verify(s->sig, s->sig_len,
                FALCON_SIG_PADDED, keys[i % KEYS].pk,
                sizeof keys[i % KEYS].pk, s->message, sizeof s->message,
                tmp, tmp_len);
            if (result != FALCON_ERR_BADSIG) {
                fprintf(stderr, "modified-message control failed: %d\n", result);
                return EXIT_FAILURE;
            }
            s->message[0] ^= 1;
        }
        printf("{\"type\":\"round\",\"round\":%zu,"
               "\"sign_total_ns\":%llu,\"verify_total_ns\":%llu,"
               "\"sign_mean_us\":%.6f,\"verify_mean_us\":%.6f,"
               "\"signature_min_bytes\":%zu,\"signature_max_bytes\":%zu,"
               "\"signature_mean_bytes\":%.3f,\"valid_verifications\":%d,"
               "\"modified_messages_rejected\":%d}\n",
               round + 1, (unsigned long long)sign_ns,
               (unsigned long long)verify_ns, (double)sign_ns / SAMPLES / 1000.0,
               (double)verify_ns / (SAMPLES * VERIFY_REPEATS) / 1000.0,
               min_bytes, max_bytes, (double)sum_bytes / SAMPLES,
               SAMPLES * VERIFY_REPEATS, SAMPLES);
        fflush(stdout);
    }
    puts("{\"type\":\"complete\",\"ok\":true}");
    free(tmp);
    free(samples);
    free(keys);
    return EXIT_SUCCESS;
}
