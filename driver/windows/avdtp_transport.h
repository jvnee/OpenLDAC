#pragma once

#include <ntddk.h>
#include <wdf.h>
#include <bthdef.h>
#include <bthioctl.h>
#include <bthddi.h>

#include "callback_route.h"
#include "open_operation.h"

typedef struct OpenLdacTeardown {
    WDFREQUEST Request;
    WDFMEMORY Memory;
    WDFIOTARGET Target;
    BOOLEAN Sdp;
    BOOLEAN Used;
    union {
        struct _BRB_L2CA_CLOSE_CHANNEL Channel;
        struct _BRB_L2CA_UNREGISTER_SERVER Server;
        struct _BRB_PSM Psm;
        HANDLE_SDP Record;
    } Buffer;
} OpenLdacTeardown;

NTSTATUS OpenLdacPrepareTeardown(WDFDEVICE device, OpenLdacTeardown *io, BOOLEAN sdp);
void OpenLdacInitializeRoutes(void);

enum { OpenLdacMediaMtu = 895 };

typedef struct OpenLdacChannel {
    OpenLdacRoute Route;
    OpenLdacTeardown *Teardown;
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
    OpenLdacRoute Route;
    OpenLdacTeardown *Teardown;
} OpenLdacListener;

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacStartListener(WDFDEVICE device, OpenLdacListener *listener,
    OpenLdacRoutedCallback callback, void *context);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacStopListener(WDFDEVICE device, OpenLdacListener *listener);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacAcceptChannel(WDFDEVICE device, OpenLdacListener *listener, OpenLdacChannel *channel, L2CAP_CHANNEL_HANDLE incoming);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacRejectChannel(WDFDEVICE device, OpenLdacListener *listener,
    BTH_ADDR peer, L2CAP_CHANNEL_HANDLE incoming);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacPublishSource(WDFDEVICE device, _Out_ HANDLE_SDP *record);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacWithdrawSource(OpenLdacTeardown *io, _Inout_ HANDLE_SDP *record);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacOpenChannel(WDFDEVICE device, OpenLdacListener *listener, OpenLdacChannel *channel,
                             USHORT mtu, WDFREQUEST parent);

void OpenLdacDetachChannel(OpenLdacChannel *channel);
void OpenLdacDetachListener(OpenLdacListener *listener);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacGetLocalAddress(OpenLdacChannel *channel, _Out_ BTH_ADDR *address);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacWritePacket(OpenLdacChannel *channel, _In_reads_bytes_(length) void *packet, ULONG length);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacReadPacket(OpenLdacChannel *channel, _Out_writes_bytes_to_(capacity, *received) void *packet,
                            ULONG capacity, ULONG timeoutMs, _Out_ ULONG *received);

_IRQL_requires_(PASSIVE_LEVEL)
NTSTATUS OpenLdacCloseChannel(OpenLdacChannel *channel);
