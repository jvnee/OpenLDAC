#include "aacenc_lib.h"
#include <stdlib.h>
#include <stdint.h>
struct Encoder { HANDLE_AACENCODER handle; };
extern "C" __declspec(dllexport) void* serein_aac_create(uint32_t bitrate, uint32_t peak) {
 if(bitrate<64000 || bitrate>320000 || peak<bitrate || peak>320000)return NULL;
 Encoder* state=(Encoder*)calloc(1,sizeof(Encoder)); if(!state)return NULL;
 if(aacEncOpen(&state->handle,0,2)!=AACENC_OK){free(state);return NULL;}
 const AACENC_PARAM names[]={AACENC_AOT,AACENC_SAMPLERATE,AACENC_CHANNELMODE,AACENC_BITRATEMODE,AACENC_BITRATE,AACENC_PEAK_BITRATE,AACENC_TRANSMUX,AACENC_AFTERBURNER};
 const UINT values[]={AOT_AAC_LC,48000,MODE_2,0,bitrate,peak,TT_MP4_RAW,1};
 for(unsigned i=0;i<sizeof(values)/sizeof(values[0]);++i)if(aacEncoder_SetParam(state->handle,names[i],values[i])!=AACENC_OK){aacEncClose(&state->handle);free(state);return NULL;}
 AACENC_InfoStruct info={};
 if(aacEncEncode(state->handle,NULL,NULL,NULL,NULL)!=AACENC_OK || aacEncInfo(state->handle,&info)!=AACENC_OK || info.frameLength!=1024 || info.inputChannels!=2){aacEncClose(&state->handle);free(state);return NULL;}
 return state;
}
extern "C" __declspec(dllexport) void serein_aac_destroy(void* context) {
 Encoder* state=(Encoder*)context;if(!state)return;aacEncClose(&state->handle);free(state);
}
extern "C" __declspec(dllexport) int serein_aac_encode(void* context,const int16_t* pcm,uint32_t samples,uint8_t* output,uint32_t capacity) {
 if(!context || !pcm || samples!=2048 || !output || capacity<2048 || capacity>8192)return -1;
 Encoder* state=(Encoder*)context;void* inputs[]={(void*)pcm};void* outputs[]={output};INT inId=IN_AUDIO_DATA,outId=OUT_BITSTREAM_DATA,inSize=4096,outSize=(INT)capacity,inElement=2,outElement=1;
 AACENC_BufDesc in={1,inputs,&inId,&inSize,&inElement},out={1,outputs,&outId,&outSize,&outElement};AACENC_InArgs args={};args.numInSamples=2048;AACENC_OutArgs result={};
 if(aacEncEncode(state->handle,&in,&out,&args,&result)!=AACENC_OK || result.numInSamples!=2048 || result.numOutBytes<0 || (UINT)result.numOutBytes>capacity)return -1;
 return result.numOutBytes;
}

extern "C" __declspec(dllexport) uint32_t serein_aac_abi(void) { return 1; }
extern "C" __declspec(dllexport) uint32_t serein_aac_bitrate(void* context) {
 if(!context)return 0;
 return aacEncoder_GetParam(((Encoder*)context)->handle,AACENC_BITRATE);
}
