/* Native benchmark for the optimized Squirrels-V v1.0 signed-message API. */
#define _POSIX_C_SOURCE 200809L
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include "api.h"
#include "katrng.h"

enum { KEYS = 10, SAMPLES = 1000, REPEATS = 10, ROUNDS = 10, MESSAGE_BYTES = 32 };
struct keypair {
    unsigned char pk[CRYPTO_PUBLICKEYBYTES], sk[CRYPTO_SECRETKEYBYTES];
};
struct sample {
    unsigned char message[MESSAGE_BYTES], signed_message[MESSAGE_BYTES + CRYPTO_BYTES];
    unsigned long long size;
};
static struct keypair keys[KEYS];
static struct sample samples[SAMPLES];

static void check(int ok, const char *what)
{
    if (!ok) {
        fprintf(stderr, "Failed: %s\n", what);
        exit(EXIT_FAILURE);
    }
}

static uint64_t now_ns(void)
{
    struct timespec ts;
    check(clock_gettime(CLOCK_MONOTONIC_RAW, &ts) == 0, "clock");
    return (uint64_t)ts.tv_sec * 1000000000 + ts.tv_nsec;
}

static void read_exact(void *dst, size_t n)
{
    check(fread(dst, 1, n, stdin) == n, "reading test vectors");
}

static void load_keys(void)
{
    for (size_t i = 0; i < KEYS; ++i) {
        uint32_t lengths[2];
        read_exact(lengths, sizeof lengths);
        const size_t mlen = lengths[0], smlen = lengths[1];
        check(mlen > 0 && mlen <= 1024 && smlen > mlen && smlen <= mlen + CRYPTO_BYTES,
              "known-answer lengths");
        unsigned char msg[1024], opened[1024 + CRYPTO_BYTES], sm[1024 + CRYPTO_BYTES];
        read_exact(keys[i].pk, sizeof keys[i].pk);
        read_exact(keys[i].sk, sizeof keys[i].sk);
        read_exact(msg, mlen);
        read_exact(sm, smlen);
        unsigned long long len = 0;
        check(crypto_sign_open(opened, &len, sm, smlen, keys[i].pk) == 0 &&
              len == mlen && memcmp(msg, opened, mlen) == 0, "known-answer verification");
    }
    check(getchar() == EOF && !ferror(stdin), "end of test vectors");
}

static void sign_all(void)
{
    for (size_t i = 0; i < SAMPLES; ++i) {
        struct sample *s = &samples[i];
        check(crypto_sign(s->signed_message, &s->size, s->message, MESSAGE_BYTES,
                          keys[i % KEYS].sk) == 0, "signing");
        check(s->size > MESSAGE_BYTES && s->size <= sizeof s->signed_message, "signature size");
    }
}

static void verify_all(int repeats)
{
    unsigned char opened[MESSAGE_BYTES + CRYPTO_BYTES];
    for (int r = 0; r < repeats; ++r) {
        for (size_t i = 0; i < SAMPLES; ++i) {
            const struct sample *s = &samples[i];
            unsigned long long len = 0;
            check(crypto_sign_open(opened, &len, s->signed_message, s->size, keys[i % KEYS].pk) == 0 &&
                  len == MESSAGE_BYTES && memcmp(opened, s->message, MESSAGE_BYTES) == 0, "verification");
        }
    }
}

int main(void)
{
    load_keys();
    FILE *random = fopen("/dev/urandom", "rb");
    unsigned char seed[48];
    check(random && fread(seed, 1, sizeof seed, random) == sizeof seed, "random seed");
    randombytes_init(seed, NULL, 256);
    printf("{\"type\":\"settings\",\"scheme\":\"Squirrels-V\",\"keys\":%d,"
           "\"known_answers_verified\":%d,\"verification_key_bytes\":%d,\"signing_key_bytes\":%d,"
           "\"signature_max_api_bytes\":%d,\"message_bytes\":%d,\"rounds\":%d,"
           "\"signatures_per_round\":%d,\"verifications_per_round\":%d,"
           "\"warmup_signatures\":%d,\"warmup_verifications\":%d,\"clock\":\"CLOCK_MONOTONIC_RAW\"}\n",
           KEYS, KEYS, CRYPTO_PUBLICKEYBYTES, CRYPTO_SECRETKEYBYTES, CRYPTO_BYTES,
           MESSAGE_BYTES, ROUNDS, SAMPLES, SAMPLES * REPEATS, SAMPLES, SAMPLES);
    fflush(stdout);
    for (int round = 0; round <= ROUNDS; ++round) {
        for (size_t i = 0; i < SAMPLES; ++i)
            check(fread(samples[i].message, 1, MESSAGE_BYTES, random) == MESSAGE_BYTES, "message");
        uint64_t start = now_ns();
        sign_all();
        uint64_t sign_ns = now_ns() - start;
        start = now_ns();
        verify_all(round == 0 ? 1 : REPEATS);
        uint64_t verify_ns = now_ns() - start;
        if (round == 0) continue;
        size_t min = CRYPTO_BYTES, max = 0, total = 0;
        for (size_t i = 0; i < SAMPLES; ++i) {
            struct sample *s = &samples[i];
            size_t bytes = s->size - MESSAGE_BYTES;
            if (bytes < min) min = bytes;
            if (bytes > max) max = bytes;
            total += bytes;
            /* The v1.0 signed message has a two-byte length and a 40-byte nonce. */
            s->signed_message[2 + 40] ^= 1;
            unsigned char opened[MESSAGE_BYTES + CRYPTO_BYTES];
            unsigned long long len = 0;
            check(crypto_sign_open(opened, &len, s->signed_message, s->size, keys[i % KEYS].pk) == -1,
                  "altered-message rejection");
        }
        printf("{\"type\":\"round\",\"round\":%d,\"sign_total_ns\":%llu,\"verify_total_ns\":%llu,"
               "\"signature_min_bytes\":%zu,\"signature_max_bytes\":%zu,\"signature_total_bytes\":%zu,"
               "\"valid_verifications\":%d,\"modified_messages_rejected\":%d}\n",
               round, (unsigned long long)sign_ns, (unsigned long long)verify_ns,
               min, max, total, SAMPLES * REPEATS, SAMPLES);
        fflush(stdout);
    }
    fclose(random);
    puts("{\"type\":\"complete\",\"ok\":true}");
}
