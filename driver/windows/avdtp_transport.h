#pragma once

#include <ntddk.h>
#include <wdf.h>
#include <bthdef.h>
#include <bthioctl.h>
#include <bthddi.h>

typedef struct OpenLdacChannel {
    WDFIOTARGET Target;
    BTH_PROFILE_DRIVER_INTERFACE Bluetooth;
    BTH_ADDR Address;
    L2CAP_CHANNEL_HANDLE Handle;
    USHORT SendMtu;
    USHORT ReceiveMtu;
} OpenLdacChannel;

// Call at PASSIVE_LEVEL from the Bluetooth profile device, serialized with
// device removal. Start with a zeroed channel and close it before releasing
// the profile device. All packet buffers must reside in nonpaged memory.
_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacOpenChannel(WDFDEVICE device, OpenLdacChannel *channel);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacGetLocalAddress(OpenLdacChannel *channel, _Out_ BTH_ADDR *address);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacWritePacket(OpenLdacChannel *channel, _In_reads_bytes_(length) void *packet, ULONG length);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacReadPacket(OpenLdacChannel *channel, _Out_writes_bytes_to_(capacity, *received) void *packet,
                            ULONG capacity, ULONG timeoutMs, _Out_ ULONG *received);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacCloseChannel(OpenLdacChannel *channel);
