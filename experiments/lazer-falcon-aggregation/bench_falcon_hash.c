/* Falcon-512 hash-to-point for the aggregation benchmark.
 * Link against common.c and shake.c from LaZer's bundled
 * Falcon-impl-20211101. This matches the hash path used by falcon_verify
 * for compressed and padded signatures: SHAKE256(salt || message),
 * followed by rejection sampling into Z_12289^512.
 */
#include <stddef.h>
#include <stdint.h>
#include "inner.h"

/* out must have room for 512 uint16_t coefficients. Returns 0 on success
 * or -1 for an invalid argument. A NULL message is valid only at length 0.
 */
int
bench_falcon_hash_to_point(uint16_t *out, const uint8_t *salt,
                          size_t salt_len, const uint8_t *message,
                          size_t msg_len)
{
    inner_shake256_context hash;

    if (out == NULL || salt == NULL || salt_len != 40
            || (message == NULL && msg_len != 0)) {
        return -1;
    }
    inner_shake256_init(&hash);
    inner_shake256_inject(&hash, salt, salt_len);
    if (msg_len != 0) {
        inner_shake256_inject(&hash, message, msg_len);
    }
    inner_shake256_flip(&hash);
    Zf(hash_to_point_vartime)(&hash, out, 9);
    return 0;
}
