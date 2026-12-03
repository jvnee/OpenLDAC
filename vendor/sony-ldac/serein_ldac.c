/* serein adapter for the unmodified Sony AOSP LDAC encoder.
 * SPDX-License-Identifier: Apache-2.0
 * Upstream copyright and license notices are preserved in the source bundle.
 */
#include <stdlib.h>
#include <math.h>
#include <string.h>
#include "ldaclib.h"

#define API __declspec(dllexport)
typedef struct {
    HANDLE_LDAC handle;
    int sfid, samples, frame_bytes;
} SereinLdac;

/* Use the same setting selection and update order as ldacBT_api.c and
 * ldacBT_internal.c. Transport framing and scheduling remain with the caller. */
static int set_quality(SereinLdac *ctx, int bytes, int initial) {
    int bands, mode, ql, qh, ol, oh, abc;
    if (bytes != 110 && bytes != 220 && bytes != 330) return -1;
    if (ctx->frame_bytes == bytes) return 0;
    if (LDAC_FAILED(ldaclib_get_encode_setting(bytes / 2, ctx->sfid,
            &bands, &mode, &ql, &qh, &ol, &oh, &abc))) return -1;
    if (initial && LDAC_FAILED(ldaclib_set_config_info(ctx->handle,
            ctx->sfid, 2, bytes - 3, 0))) return -1;
    if (LDAC_FAILED(ldaclib_set_encode_info(ctx->handle,
            bands, mode, ql, qh, ol, oh, abc))) return -1;
    if (!initial && LDAC_FAILED(ldaclib_set_encode_frame_length(ctx->handle, bytes - 3))) return -1;
    ctx->frame_bytes = bytes;
    return 0;
}

API unsigned serein_ldac_abi(void) { return 1; }
API void serein_ldac_destroy(SereinLdac *ctx) {
    if (!ctx) return;
    if (ctx->handle) ldaclib_free_handle(ctx->handle);
    free(ctx);
}
API SereinLdac *serein_ldac_create(int rate) {
    if (rate != 44100 && rate != 48000 && rate != 88200 && rate != 96000) return NULL;
    SereinLdac *ctx = calloc(1, sizeof(*ctx));
    if (!ctx) return NULL;
    ctx->handle = ldaclib_get_handle();
    if (!ctx->handle || LDAC_FAILED(ldaclib_get_sampling_rate_index(rate, &ctx->sfid)) ||
        LDAC_FAILED(ldaclib_get_frame_samples(ctx->sfid, &ctx->samples)) ||
        set_quality(ctx, 330, 1) || LDAC_FAILED(ldaclib_init_encode(ctx->handle))) {
        serein_ldac_destroy(ctx);
        return NULL;
    }
    return ctx;
}
API int serein_ldac_encode(SereinLdac *ctx, int frame_bytes,
        const double *left, const double *right, unsigned samples,
        unsigned char *output, unsigned capacity) {
    if (!ctx || !left || !right || !output || samples != (unsigned)ctx->samples ||
        capacity < 330 || (frame_bytes != 110 && frame_bytes != 220 && frame_bytes != 330)) return -1;
    float l[256], r[256];
    for (unsigned i = 0; i < samples; i++) {
        if (!isfinite(left[i]) || !isfinite(right[i]) ||
            left[i] < -1 || left[i] > 1 || right[i] < -1 || right[i] > 1) return -1;
        l[i] = (float)left[i]; r[i] = (float)right[i];
    }
    if (set_quality(ctx, frame_bytes, 0)) return -1;
    char *pcm[2] = {(char *)l, (char *)r};
    int wrote = 0, sfid, cci, length, status;
    /* Match ldacBT's separate padded header buffer: pack_store touches bytes
     * beyond the 24-bit header and must not overwrite the encoded payload. */
    unsigned char header[5] = {0};
    if (LDAC_FAILED(ldaclib_encode(ctx->handle, pcm, LDAC_SMPL_FMT_F32, output + 3, &wrote)) ||
        wrote != frame_bytes - 3 ||
        LDAC_FAILED(ldaclib_get_config_info(ctx->handle, &sfid, &cci, &length, &status)) ||
        LDAC_FAILED(ldaclib_set_frame_header(ctx->handle, header, sfid, cci, length, status))) return -1;
    memcpy(output, header, 3);
    return wrote + 3;
}
