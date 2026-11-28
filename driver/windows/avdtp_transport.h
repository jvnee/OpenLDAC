#pragma once

#include <ntddk.h>
#include <wdf.h>
#include <bthdef.h>
#include <bthioctl.h>
#include <bthddi.h>

enum { OpenLdacMediaMtu = 895 };

typedef struct OpenLdacChannel {
    WDFWORKITEM DisconnectWork;
    WDFDEVICE Device;
    WDFIOTARGET Target;
    BTH_PROFILE_DRIVER_INTERFACE Bluetooth;
    BTH_ADDR Address;
    L2CAP_CHANNEL_HANDLE Handle;
    USHORT SendMtu;
    USHORT ReceiveMtu;
    volatile LONG Disconnected;
    BOOLEAN Inbound;
} OpenLdacChannel;

typedef struct OpenLdacListener {
    BTH_PROFILE_DRIVER_INTERFACE Bluetooth;
    L2CAP_SERVER_HANDLE Handle;
    BTH_ADDR Peer;
    USHORT Psm;
    BOOLEAN DeviceReferenced;
} OpenLdacListener;

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacStartListener(WDFDEVICE device, OpenLdacListener *listener,
    PFNBTHPORT_INDICATION_CALLBACK callback, void *context);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacStopListener(WDFDEVICE device, OpenLdacListener *listener);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacAcceptChannel(WDFDEVICE device, OpenLdacChannel *channel, L2CAP_CHANNEL_HANDLE incoming);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacRejectChannel(WDFDEVICE device, OpenLdacListener *listener,
    BTH_ADDR peer, L2CAP_CHANNEL_HANDLE incoming);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacPublishSource(WDFDEVICE device, _Out_ HANDLE_SDP *record);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacWithdrawSource(WDFDEVICE device, _Inout_ HANDLE_SDP *record);

// Call at PASSIVE_LEVEL from the Bluetooth profile device, serialized with
// device removal. Start with a zeroed channel and close it before releasing
// the profile device. All packet buffers must reside in nonpaged memory.
_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacOpenChannel(WDFDEVICE device, OpenLdacChannel *channel);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacOpenMediaChannel(WDFDEVICE device, OpenLdacChannel *channel);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacGetLocalAddress(OpenLdacChannel *channel, _Out_ BTH_ADDR *address);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacWritePacket(OpenLdacChannel *channel, _In_reads_bytes_(length) void *packet, ULONG length);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacReadPacket(OpenLdacChannel *channel, _Out_writes_bytes_to_(capacity, *received) void *packet,
                            ULONG capacity, ULONG timeoutMs, _Out_ ULONG *received);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacCloseChannel(OpenLdacChannel *channel);
