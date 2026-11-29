#include <windows.h>
#include <math.h>
#include <stdio.h>
#include <string.h>
#include "sbc.h"

typedef void *(*create_fn)(void);
typedef void (*destroy_fn)(void *);
typedef int (*encode_fn)(void *, int, int, int, int, int, const int16_t *, const int16_t *, unsigned, void *, unsigned);

int main(int argc, char **argv) {
    if (argc != 2) return 1;
    HMODULE dll = LoadLibraryExA(argv[1], NULL, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    if (!dll) return 2;
    create_fn create = (create_fn)GetProcAddress(dll, "openldac_sbc_create");
    destroy_fn destroy = (destroy_fn)GetProcAddress(dll, "openldac_sbc_destroy");
    encode_fn encode = (encode_fn)GetProcAddress(dll, "openldac_sbc_encode_v2");
    if (!create || !destroy || !encode) return 3;
    unsigned cases = 0;
    for (int mode = 1; mode <= 3; ++mode) for (int blocks = 4; blocks <= 16; blocks += 4)
    for (int subbands = 4; subbands <= 8; subbands += 4) for (int allocation = 0; allocation <= 1; ++allocation) {
        void *encoder = create();
        sbc_t decoder; sbc_reset(&decoder);
        if (!encoder) return 4;
        int16_t left[128], right[128], decoded_left[128], decoded_right[128];
        unsigned char data[1024];
        int legal = (mode == 1 ? 16 : 32) * subbands;
        if (legal > 250) legal = 250;
        for (int pass = 0; pass < 3; ++pass) {
            int bitpool = pass == 0 ? 2 : pass == 1 ? 38 : legal;
            unsigned samples = blocks * subbands;
            for (unsigned i = 0; i < samples; ++i) { left[i] = (int16_t)(7000 * sin(i * 0.09)); right[i] = (int16_t)(5000 * cos(i * 0.07)); }
            int expected = 4 + subbands + (blocks * bitpool * (mode == 1 ? 2 : 1) + (mode == 3 ? subbands : 0) + 7) / 8;
            memset(data, 0x55, sizeof(data));
            if (encode(encoder, mode, bitpool, blocks, subbands, allocation, left, right, samples, data, expected - 1) >= 0 || data[0] != 0x55) return 5;
            int length = encode(encoder, mode, bitpool, blocks, subbands, allocation, left, right, samples, data, sizeof(data));
            if (length != expected || data[0] != 0x9c || data[2] != bitpool) {
                printf("SBC mismatch: mode=%d blocks=%d subbands=%d allocation=%d bitpool=%d expected=%d actual=%d header=%02x/%02x\n", mode, blocks, subbands, allocation, bitpool, expected, length, data[0], data[2]);
                return 6;
            }
            struct sbc_frame frame;
            if (sbc_decode(&decoder, data, length, &frame, decoded_left, 1, decoded_right, 1) < 0) return 7;
            if (frame.mode != mode || frame.bam != allocation || frame.nblocks != blocks || frame.nsubbands != subbands || frame.bitpool != bitpool) return 8;
            ++cases;
        }
        if (encode(encoder, mode, legal + 1, blocks, subbands, allocation, left, right, blocks * subbands, data, sizeof(data)) >= 0) return 9;
        if (encode(encoder, mode, 38, blocks, subbands, allocation, left, right, 0, data, sizeof(data)) >= 0) return 10;
        destroy(encoder);
    }
    FreeLibrary(dll);
    printf("SBC DLL: %u configurations decoded with exact headers, bounded buffers and legal bitpool limits.\n", cases);
    return 0;
}
