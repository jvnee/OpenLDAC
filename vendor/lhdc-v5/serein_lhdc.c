/* serein LHDC V5 adapter. SPDX-License-Identifier: Apache-2.0 */
#include <stdlib.h>
#include <math.h>
#include "lhdcv5_enc.h"
#define API __declspec(dllexport)
typedef struct { lhdcv5_enc_t *encoder; unsigned bits, capacity; } SereinLhdc;
API unsigned serein_lhdc_abi(void) { return 1; }
API void serein_lhdc_destroy(SereinLhdc *ctx) {
    if(ctx){if(ctx->encoder)lhdcv5_enc_free(ctx->encoder);free(ctx);}
}
API SereinLhdc *serein_lhdc_create(unsigned bits,unsigned capacity) {
    if((bits!=16 && bits!=24) || capacity<300 || capacity>881)return NULL;
    SereinLhdc *ctx=calloc(1,sizeof(*ctx));if(!ctx)return NULL;
    ctx->bits=bits;ctx->capacity=capacity;ctx->encoder=lhdcv5_enc_new(LHDC_VERSION_1);
    unsigned block=0;
    if(!ctx->encoder || lhdcv5_enc_init_encoder(ctx->encoder,48000,bits,LHDC_QUALITY_LOW,capacity,LHDC_ENC_INTERVAL_20MS) ||
       lhdcv5_enc_get_block_size(ctx->encoder,&block) || block!=240) {
        serein_lhdc_destroy(ctx);return NULL;
    }
    return ctx;
}
API int serein_lhdc_encode(SereinLhdc *ctx,const double *left,const double *right,unsigned samples,
        unsigned char *output,unsigned capacity,unsigned *frames) {
    if(!ctx || !left || !right || !output || !frames || samples!=240 || capacity<ctx->capacity)return -1;
    unsigned char pcm[1440];unsigned width=ctx->bits/8;
    for(unsigned i=0;i<240;i++) {
        double values[2]={left[i],right[i]};
        for(unsigned ch=0;ch<2;ch++) {
            double value=values[ch];if(!isfinite(value) || value < -1 || value > 1)return -1;
            double scale=ctx->bits==24 ? 8388608.0 : 32768.0;
            long long rounded=llround(value*scale);
            if(rounded>=(long long)scale)rounded=(long long)scale-1;
            unsigned sample=(unsigned)(int)rounded;
            for(unsigned byte=0;byte<width;byte++)pcm[(i*2+ch)*width+byte]=(unsigned char)(sample>>(byte*8));
        }
    }
    unsigned wrote=0;*frames=0;
    if(lhdcv5_enc_encode(ctx->encoder,pcm,240*2*width,output,capacity,&wrote,frames) ||
       wrote>ctx->capacity || *frames>63 || (wrote==0)!=(*frames==0))return -1;
    return (int)wrote;
}
