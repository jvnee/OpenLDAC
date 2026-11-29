#include "sbc.h"
#include <stdlib.h>

__declspec(dllexport) void *openldac_sbc_create(void) {
    sbc_t *context = malloc(sizeof(*context));
    if (context) sbc_reset(context);
    return context;
}

__declspec(dllexport) void openldac_sbc_destroy(void *context) {
    free(context);
}

__declspec(dllexport) int openldac_sbc_encode_v2(void *context, int mode, int bitpool,
    int blocks, int subbands, int allocation, const int16_t *left, const int16_t *right,
    unsigned samples, void *output, unsigned size) {
    if (!context || !left || !right || !output || mode < SBC_MODE_DUAL_CHANNEL || mode > SBC_MODE_JOINT_STEREO ||
        (blocks != 4 && blocks != 8 && blocks != 12 && blocks != 16) || (subbands != 4 && subbands != 8) ||
        (allocation != SBC_BAM_LOUDNESS && allocation != SBC_BAM_SNR) || samples != (unsigned)(blocks * subbands) ||
        bitpool < 2 || bitpool > 250 || bitpool > (mode == SBC_MODE_DUAL_CHANNEL ? 16 : 32) * subbands) return -1;
    struct sbc_frame frame = { false, SBC_FREQ_48K, mode, allocation, blocks, subbands, bitpool };
    unsigned encoded = sbc_get_frame_size(&frame);
    if (!encoded || encoded > size) return -1;
    if (sbc_encode(context, left, 1, right, 1, &frame, output, size) < 0) return -1;
    return (int)encoded;
}

__declspec(dllexport) int openldac_sbc_encode(void *context, int mode, int bitpool,
    const int16_t *left, const int16_t *right, void *output, unsigned size) {
    if (!context || mode < SBC_MODE_DUAL_CHANNEL || mode > SBC_MODE_JOINT_STEREO || bitpool < 2 || bitpool > 53)
        return -1;
    struct sbc_frame frame = { false, SBC_FREQ_48K, mode, SBC_BAM_LOUDNESS, 16, 8, bitpool };
    unsigned encoded = sbc_get_frame_size(&frame);
    if (!encoded || encoded > size) return -1;
    if (sbc_encode(context, left, 1, right, 1, &frame, output, size) < 0) return -1;
    return (int)encoded;
}
