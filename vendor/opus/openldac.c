#include <opus.h>
#include <math.h>

/* Fixed public ABI: stereo float PCM, 48 kHz, 20 ms, 256 kbps CBR. */
__declspec(dllexport) void *openldac_opus_create(void) {
    int error;
    OpusEncoder *encoder = opus_encoder_create(48000, 2, OPUS_APPLICATION_AUDIO, &error);
    if (!encoder) return 0;
    if (opus_encoder_ctl(encoder, OPUS_SET_BITRATE(256000)) != OPUS_OK ||
        opus_encoder_ctl(encoder, OPUS_SET_VBR(0)) != OPUS_OK ||
        opus_encoder_ctl(encoder, OPUS_SET_COMPLEXITY(8)) != OPUS_OK) {
        opus_encoder_destroy(encoder);
        return 0;
    }
    return encoder;
}

__declspec(dllexport) int openldac_opus_encode(void *encoder, const float *pcm,
                                           unsigned samples, unsigned char *output,
                                           unsigned capacity) {
    if (!encoder || !pcm || !output || samples != 960 || capacity < 640) return OPUS_BAD_ARG;
    for (unsigned i = 0; i < 1920; ++i) if (!isfinite(pcm[i])) return OPUS_BAD_ARG;
    return opus_encode_float(encoder, pcm, 960, output, 640);
}

__declspec(dllexport) void openldac_opus_destroy(void *encoder) {
    if (encoder) opus_encoder_destroy(encoder);
}
