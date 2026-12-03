/* Offline adapter parity against the pinned upstream public ldacBT API. */
#include <stdio.h>
#include <string.h>
#include <math.h>
#include "ldacBT.h"
#include "../vendor/sony-ldac/serein_ldac.c"
int main(void) {
    int rates[]={44100,48000,88200,96000}, sizes[]={330,220,110};
    for(int r=0;r<4;r++) for(int q=0;q<3;q++) {
        int rate=rates[r], hop=rate>48000 ? 256 : 128;
        SereinLdac *own=serein_ldac_create(rate);
        HANDLE_LDAC_BT ref=ldacBT_get_handle();
        if(!own || !ref || ldacBT_init_handle_encode(ref,895,q,LDACBT_CHANNEL_MODE_STEREO,LDACBT_SMPL_FMT_F32,rate)) return 1;
        unsigned char actual[330*32], expected[330*40], out[1024];
        int used=0,total=0;
        for(int block=0;block<32;block++) {
            double left[256],right[256]; float interleaved[512];
            for(int i=0;i<hop;i++) {
                int t=block*hop+i;
                left[i]=.3*sin(6.283185307179586*440*t/rate);
                right[i]=.2*sin(6.283185307179586*997*t/rate);
                if(block%8==4){left[i]=i==0 ? .8 : 0;right[i]=i==hop/2 ? -.6 : 0;}
                interleaved[i*2]=(float)left[i];interleaved[i*2+1]=(float)right[i];
            }
            if(serein_ldac_encode(own,sizes[q],left,right,hop,out,sizeof(out))!=sizes[q])return 2;
            memcpy(actual+block*sizes[q],out,sizes[q]);
            for(int offset=0;offset<hop;offset+=128) {
                int bytes=0,frames=0;
                if(ldacBT_encode(ref,interleaved+2*offset,&used,out,&bytes,&frames))return 3;
                if(total+bytes>(int)sizeof(expected))return 4;
                memcpy(expected+total,out,bytes);total+=bytes;
            }
        }
        for(int flush=0;flush<16 && total<32*sizes[q];flush++) {
            int bytes=0,frames=0;
            if(ldacBT_encode(ref,NULL,&used,out,&bytes,&frames))return 5;
            if(total+bytes>(int)sizeof(expected))return 6;
            memcpy(expected+total,out,bytes);total+=bytes;
        }
        if(total<32*sizes[q] || memcmp(actual,expected,32*sizes[q])) {
            int first=0;while(first<32*sizes[q] && actual[first]==expected[first])first++;
            fprintf(stderr,"LDAC parity failed: %d Hz, %d bytes, first difference frame %d byte %d (%02x/%02x), ref total %d\n",rate,sizes[q],first/sizes[q],first%sizes[q],actual[first],expected[first],total);return 7;
        }
        serein_ldac_destroy(own);ldacBT_free_handle(ref);
        printf("Sony AOSP parity: %d Hz, %d-byte frames, 32 frames identical\n",rate,sizes[q]);
    }
    for(int r=0;r<4;r++) {
        int rate=rates[r],hop=rate>48000 ? 256 : 128;
        SereinLdac *changing=serein_ldac_create(rate),*steady=serein_ldac_create(rate);
        if(!changing || !steady)return 8;
        double left[256]={0},right[256]={0};unsigned char a[330],b[330];
        left[0]=NAN;
        if(serein_ldac_encode(changing,330,left,right,hop,a,sizeof(a))!=-1)return 9;
        left[0]=0;
        for(int frame=0;frame<24;frame++) {
            int bytes=frame<6 || frame>=18 ? 330 : frame<12 ? 220 : 110;
            for(int i=0;i<hop;i++){left[i]=.3*sin((frame*hop+i)*.11);right[i]=.2*cos((frame*hop+i)*.07);}
            if(serein_ldac_encode(changing,bytes,left,right,hop,a,sizeof(a))!=bytes ||
               serein_ldac_encode(steady,330,left,right,hop,b,sizeof(b))!=330)return 10;
            if(bytes==330 && memcmp(a,b,330))return 11;
        }
        serein_ldac_destroy(changing);serein_ldac_destroy(steady);
        printf("Sony AOSP switching: %d Hz, overlap preserved across all tiers; invalid input rejected\n",rate);
    }
    return 0;
}
