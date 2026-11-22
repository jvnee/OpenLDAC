#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include "ldacBT.h"

int main(int argc, char **argv) {
    if (argc != 3 || (strcmp(argv[2], "660") != 0 && strcmp(argv[2], "990") != 0)) {
        fprintf(stderr, "Usage: ldac-fixture <output.ldac> <660|990>\n");
        return 2;
    }
    const int rate = 48000;
    const int quality = strcmp(argv[2], "990") == 0 ? LDACBT_EQMID_HQ : LDACBT_EQMID_SQ;
    HANDLE_LDAC_BT encoder = ldacBT_get_handle();
    if (!encoder) {
        return 1;
    }
    if (ldacBT_init_handle_encode(encoder, 679, quality, LDACBT_CHANNEL_MODE_STEREO,
                                 LDACBT_SMPL_FMT_S16, rate) != 0) {
        fprintf(stderr, "init failed: %#x\n", ldacBT_get_error_code(encoder));
        ldacBT_free_handle(encoder);
        return 1;
    }
    FILE *out = fopen(argv[1], "wb");
    if (!out) {
        ldacBT_free_handle(encoder);
        return 1;
    }
    const int hops = 750;
    size_t bytes = 0;
    int frames = 0;
    int failed = 0;
    for (int block = 0; block <= hops; ++block) {
        int16_t pcm[256];
        for (int i = 0; i < 128; ++i) {
            const int position = block * 128 + i;
            const int half_note = position % (rate / 2);
            const double frequency = (position / (rate / 2)) % 2 == 0 ? 440.0 : 660.0;
            double gain = fmin(1.0, fmin(half_note, rate / 2 - half_note) / 960.0);
            if (position < rate / 5 || position >= hops * 128 - rate / 5) {
                gain = 0;
            }
            const int16_t sample = (int16_t)(1200 * gain *
                                    sin(6.283185307179586 * frequency * position / rate));
            pcm[2 * i] = pcm[2 * i + 1] = sample;
        }
        unsigned char data[LDACBT_MAX_NBYTES];
        int used, length, count;
        if (ldacBT_encode(encoder, block < hops ? pcm : NULL, &used, data, &length, &count)
                || length < 0 || (size_t)length > sizeof(data)
                || fwrite(data, 1, (size_t)length, out) != (size_t)length) {
            fprintf(stderr, "encode/write failed: %#x\n", ldacBT_get_error_code(encoder));
            failed = 1;
            break;
        }
        bytes += (size_t)length;
        frames += count;
    }
    if (fclose(out) != 0) {
        failed = 1;
    }
    ldacBT_free_handle(encoder);
    printf("%zu bytes, %d frames, %d Hz stereo, quality index %d\n", bytes, frames, rate, quality);
    return failed;
}
