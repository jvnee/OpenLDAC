#include <windows.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>

typedef void *(*create_fn)(void);
typedef void (*destroy_fn)(void *);
typedef int (*encode_fn)(void *, const float *, unsigned, unsigned char *, unsigned);
typedef void *(*decoder_create_fn)(int, int, int *);
typedef int (*decode_fn)(void *, const unsigned char *, int, float *, int, int);

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    HMODULE library = LoadLibraryExA(argv[1], NULL, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    if (!library) return 3;
    create_fn create = (create_fn)GetProcAddress(library, "openldac_opus_create");
    destroy_fn destroy = (destroy_fn)GetProcAddress(library, "openldac_opus_destroy");
    encode_fn encode = (encode_fn)GetProcAddress(library, "openldac_opus_encode");
    decoder_create_fn decoder_create = (decoder_create_fn)GetProcAddress(library, "opus_decoder_create");
    destroy_fn decoder_destroy = (destroy_fn)GetProcAddress(library, "opus_decoder_destroy");
    decode_fn decode = (decode_fn)GetProcAddress(library, "opus_decode_float");
    if (!create || !destroy || !encode || !decoder_create || !decoder_destroy || !decode) return 4;
    int error;
    void *encoder = create();
    void *decoder = decoder_create(48000, 2, &error);
    if (!encoder || !decoder || error) return 5;
    float pcm[1920], restored[1920];
    unsigned char packet[640];
    double energy = 0, leakage = 0;
    for (unsigned frame = 0; frame < 50; ++frame) {
        for (unsigned sample = 0; sample < 960; ++sample) {
            pcm[2 * sample] = (float)(0.25 * sin((frame * 960 + sample) * 440.0 * 6.28318530718 / 48000));
            pcm[2 * sample + 1] = 0;
        }
        if (encode(encoder, pcm, 960, packet, 640) != 640) return 6;
        if (decode(decoder, packet, 640, restored, 960, 0) != 960) return 7;
        if (frame > 2) for (unsigned sample = 0; sample < 960; ++sample) {
            if (!isfinite(restored[2 * sample]) || !isfinite(restored[2 * sample + 1])) return 8;
            energy += restored[2 * sample] * restored[2 * sample];
            leakage += restored[2 * sample + 1] * restored[2 * sample + 1];
        }
    }
    if (energy < 900 || energy > 1900 || leakage > energy * 0.01) return 9;
    if (encode(encoder, pcm, 128, packet, 640) >= 0 || encode(encoder, pcm, 960, packet, 639) >= 0) return 10;
    pcm[0] = NAN;
    if (encode(encoder, pcm, 960, packet, 640) >= 0) return 11;
    destroy(encoder); decoder_destroy(decoder); FreeLibrary(library);
    puts("Opus DLL: 50 CBR packets decoded, stereo isolation and invalid inputs passed.");
    return 0;
}
