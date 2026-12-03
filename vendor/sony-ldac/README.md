Sony AOSP LDAC encoder option

Upstream: https://android.googlesource.com/platform/external/libldac/
Revision: eeee1a3f5f8df1282e3a6d297085885fd886737b
Copyright (C) 2003-2017 Sony Corporation. Apache License 2.0.

The upstream implementation is unmodified. serein_ldac.c is serein's Apache-2.0
adapter. It calls the same upstream core setting selection, frame length updates,
and encoding functions as ldacBT, without its transport packet batching. The
application supplies the transport, timing, and adaptive quality policy.

Build with tools/build-sony-ldac.ps1. Its output includes the pinned upstream
source archive, upstream license, and adapter source. Keep those files beside
the DLL when packaging. This option is not a claim of Sony certification or
endorsement. The existing serein encoder remains the default pending physical
receiver acceptance of this integration.
