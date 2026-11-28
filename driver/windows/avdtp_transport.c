#include "avdtp_transport.h"
#include <ntiologc.h>
#include "source_record.h"
#include "bluetooth_timeout.h"

#if defined(OPENLDAC_TRACE_BLUETOOTH)
static void TraceOpen(WDFDEVICE device, ULONG step, NTSTATUS status) {
    PIO_ERROR_LOG_PACKET entry = IoAllocateErrorLogEntry(
        WdfDeviceWdmGetDeviceObject(device), sizeof(IO_ERROR_LOG_PACKET) + sizeof(ULONG));
    if (entry == NULL) return;
    entry->ErrorCode = IO_ERR_DRIVER_ERROR;
    entry->UniqueErrorValue = step;
    entry->FinalStatus = status;
    entry->DumpDataSize = 2 * sizeof(ULONG);
    entry->DumpData[0] = step;
    entry->DumpData[1] = (ULONG)status;
    IoWriteErrorLogEntry(entry);
}
#else
static void TraceOpen(WDFDEVICE device, ULONG step, NTSTATUS status) {
    UNREFERENCED_PARAMETER(device);
    UNREFERENCED_PARAMETER(step);
    UNREFERENCED_PARAMETER(status);
}
#endif

static const GUID profileInterface = {
    0x94a59aa8, 0x4383, 0x4286, {0xaa, 0x4f, 0x34, 0xa1, 0x60, 0xf4, 0, 4}
};

enum { AvdtpPsm = 0x19, RequestTimeoutMs = 10000 };
C_ASSERT(sizeof(SourceServiceRecord) == 71);

NTSTATUS OpenLdacPublishSource(WDFDEVICE device, HANDLE_SDP *record) {
    *record = 0;
    WDF_MEMORY_DESCRIPTOR input, output;
    WDF_REQUEST_SEND_OPTIONS options;
    WDF_MEMORY_DESCRIPTOR_INIT_BUFFER(&input, (void *)SourceServiceRecord, sizeof(SourceServiceRecord));
    WDF_MEMORY_DESCRIPTOR_INIT_BUFFER(&output, record, sizeof(*record));
    WDF_REQUEST_SEND_OPTIONS_INIT(&options, WDF_REQUEST_SEND_OPTION_TIMEOUT);
    WDF_REQUEST_SEND_OPTIONS_SET_TIMEOUT(&options, WDF_REL_TIMEOUT_IN_MS(RequestTimeoutMs));
    NTSTATUS status = WdfIoTargetSendIoctlSynchronously(WdfDeviceGetIoTarget(device), NULL,
        IOCTL_BTH_SDP_SUBMIT_RECORD, &input, &output, &options, NULL);
    TraceOpen(device, 10, status);
    return status;
}

NTSTATUS OpenLdacWithdrawSource(WDFDEVICE device, HANDLE_SDP *record) {
    if (*record == 0) return STATUS_SUCCESS;
    WDF_MEMORY_DESCRIPTOR input;
    WDF_REQUEST_SEND_OPTIONS options;
    WDF_MEMORY_DESCRIPTOR_INIT_BUFFER(&input, record, sizeof(*record));
    WDF_REQUEST_SEND_OPTIONS_INIT(&options, WDF_REQUEST_SEND_OPTION_TIMEOUT);
    WDF_REQUEST_SEND_OPTIONS_SET_TIMEOUT(&options, WDF_REL_TIMEOUT_IN_MS(RequestTimeoutMs));
    NTSTATUS status = WdfIoTargetSendIoctlSynchronously(WdfDeviceGetIoTarget(device), NULL,
        IOCTL_BTH_SDP_REMOVE_RECORD, &input, NULL, &options, NULL);
    if (NT_SUCCESS(status)) *record = 0;
    return status;
}

static void ChannelIndication(PVOID context, INDICATION_CODE indication,
                              PINDICATION_PARAMETERS_ENHANCED parameters) {
    UNREFERENCED_PARAMETER(parameters);
    OpenLdacChannel *channel = context;
    if (indication == IndicationRemoteDisconnect) {
        InterlockedExchange(&channel->Disconnected, TRUE);
        WdfWorkItemEnqueue(channel->DisconnectWork);
    }
}

static void ClearChannel(OpenLdacChannel *channel) {
    WDFWORKITEM disconnectWork = channel->DisconnectWork;
    RtlZeroMemory(channel, sizeof(*channel));
    channel->DisconnectWork = disconnectWork;
}

static NTSTATUS Submit(WDFIOTARGET target, void *brb, ULONG size) {
    WDF_MEMORY_DESCRIPTOR argument;
    WDF_REQUEST_SEND_OPTIONS options;
    WDF_MEMORY_DESCRIPTOR_INIT_BUFFER(&argument, brb, size);
    WDF_REQUEST_SEND_OPTIONS_INIT(&options, WDF_REQUEST_SEND_OPTION_TIMEOUT);
    WDF_REQUEST_SEND_OPTIONS_SET_TIMEOUT(&options, WDF_REL_TIMEOUT_IN_MS(RequestTimeoutMs));
    return WdfIoTargetSendInternalIoctlOthersSynchronously(
        target, NULL, IOCTL_INTERNAL_BTH_SUBMIT_BRB, &argument, NULL, NULL, &options, NULL);
}

static NTSTATUS PeerInfo(WDFDEVICE device, BTH_DEVICE_INFO *peer) {
    WDFIOTARGET target = WdfDeviceGetIoTarget(device);
    WDF_MEMORY_DESCRIPTOR output;
    WDF_REQUEST_SEND_OPTIONS options;
    WDF_MEMORY_DESCRIPTOR_INIT_BUFFER(&output, peer, sizeof(*peer));
    WDF_REQUEST_SEND_OPTIONS_INIT(&options, WDF_REQUEST_SEND_OPTION_TIMEOUT);
    WDF_REQUEST_SEND_OPTIONS_SET_TIMEOUT(&options, WDF_REL_TIMEOUT_IN_MS(RequestTimeoutMs));
    ULONG_PTR returned = 0;
    NTSTATUS status = WdfIoTargetSendInternalIoctlSynchronously(
        target, NULL, IOCTL_INTERNAL_BTHENUM_GET_DEVINFO, NULL, &output, &options, &returned);
    TraceOpen(device, 1, status);
    if (!NT_SUCCESS(status)) return status;
    if (returned < sizeof(*peer) || (peer->flags & BDIF_ADDRESS) == 0 || peer->address == 0)
        return STATUS_DEVICE_PROTOCOL_ERROR;
    return (peer->flags & BDIF_PAIRED) != 0 ? STATUS_SUCCESS : STATUS_ACCESS_DENIED;
}

static NTSTATUS OpenChannel(WDFDEVICE device, OpenLdacChannel *channel, L2CAP_CHANNEL_HANDLE incoming, USHORT mtu) {
    if (channel->Handle != NULL) return STATUS_INVALID_DEVICE_STATE;
    WDFIOTARGET target = WdfDeviceGetIoTarget(device);
    BTH_DEVICE_INFO peer = {0};
    NTSTATUS status = PeerInfo(device, &peer);
    if (!NT_SUCCESS(status)) return status;

    BTH_PROFILE_DRIVER_INTERFACE *bluetooth = &channel->Bluetooth;
    status = WdfFdoQueryForInterface(device, &profileInterface, &bluetooth->Interface,
                                    sizeof(*bluetooth), BTHDDI_PROFILE_DRIVER_INTERFACE_VERSION_FOR_QI, NULL);
    TraceOpen(device, 2, status);
    if (!NT_SUCCESS(status)) return status;

#if defined(OPENLDAC_TRACE_BLUETOOTH)
    struct _BRB_GET_LOCAL_BD_ADDR local = {0};
    bluetooth->BthInitializeBrb((PBRB)&local, BRB_HCI_GET_LOCAL_BD_ADDR);
    TraceOpen(device, 7, Submit(target, &local, sizeof(local)));
#endif

    struct _BRB_L2CA_OPEN_ENHANCED_CHANNEL *open = (struct _BRB_L2CA_OPEN_ENHANCED_CHANNEL *)
        bluetooth->BthAllocateBrb(incoming == NULL ? BRB_L2CA_OPEN_ENHANCED_CHANNEL :
            BRB_L2CA_OPEN_ENHANCED_CHANNEL_RESPONSE, 'cLdO');
    if (open == NULL) {
        bluetooth->Interface.InterfaceDereference(bluetooth->Interface.Context);
        ClearChannel(channel);
        return STATUS_INSUFFICIENT_RESOURCES;
    }
    open->BtAddress = peer.address;
    if (incoming == NULL) open->Psm = AvdtpPsm;
    else {
        open->ChannelHandle = incoming;
        open->Response = CONNECT_RSP_RESULT_SUCCESS;
    }
    open->ChannelFlags = CF_LINK_AUTHENTICATED | CF_LINK_ENCRYPTED;
    open->ConfigOut.Flags = CFG_MTU | CFG_ENHANCED;
    open->ConfigOut.ModeConfig.Flags = CM_BASIC;
    open->ConfigOut.Mtu.Min = L2CAP_MIN_MTU;
    open->ConfigOut.Mtu.Max = mtu;
    open->ConfigOut.Mtu.Preferred = mtu;
    open->ConfigIn.Flags = CFG_MTU;
    open->ConfigIn.Mtu = open->ConfigOut.Mtu;
    open->CallbackFlags = CALLBACK_DISCONNECT;
    open->Callback = ChannelIndication;
    open->CallbackContext = channel;
    open->ReferenceObject = WdfDeviceWdmGetDeviceObject(device);
    open->IncomingQueueDepth = 8;

    TraceOpen(device, 8, (NTSTATUS)open->Hdr.Length);
    TraceOpen(device, 9, (NTSTATUS)open->Hdr.Type);
    WdfObjectReference(device);
    status = Submit(target, open, sizeof(*open));
    TraceOpen(device, 3, status);
    TraceOpen(device, 4, open->Hdr.Status);
    TraceOpen(device, 5, (NTSTATUS)open->Hdr.BtStatus);
    TraceOpen(device, 6, (NTSTATUS)open->Response);
    if (!NT_SUCCESS(status) || open->ChannelHandle == NULL) {
        bluetooth->BthFreeBrb((PBRB)open);
        bluetooth->Interface.InterfaceDereference(bluetooth->Interface.Context);
        ClearChannel(channel);
        WdfObjectDereference(device);
        return NT_SUCCESS(status) ? STATUS_DEVICE_PROTOCOL_ERROR : status;
    }
    channel->Target = target;
    channel->Device = device;
    channel->Address = peer.address;
    channel->Handle = open->ChannelHandle;
    channel->SendMtu = open->OutResults.Params.Mtu;
    channel->ReceiveMtu = open->InResults.Params.Mtu;
    channel->Inbound = incoming != NULL;
    bluetooth->BthFreeBrb((PBRB)open);
    if (channel->SendMtu < L2CAP_MIN_MTU || channel->SendMtu > mtu ||
        channel->ReceiveMtu < L2CAP_MIN_MTU || channel->ReceiveMtu > mtu) {
        OpenLdacCloseChannel(channel);
        return STATUS_DEVICE_PROTOCOL_ERROR;
    }
    return STATUS_SUCCESS;
}

NTSTATUS OpenLdacOpenChannel(WDFDEVICE device, OpenLdacChannel *channel) {
    return OpenChannel(device, channel, NULL, L2CAP_DEFAULT_MTU);
}

NTSTATUS OpenLdacOpenMediaChannel(WDFDEVICE device, OpenLdacChannel *channel) {
    return OpenChannel(device, channel, NULL, OpenLdacMediaMtu);
}

NTSTATUS OpenLdacAcceptChannel(WDFDEVICE device, OpenLdacChannel *channel, L2CAP_CHANNEL_HANDLE incoming) {
    if (incoming == NULL) return STATUS_INVALID_PARAMETER;
    return OpenChannel(device, channel, incoming, L2CAP_DEFAULT_MTU);
}

NTSTATUS OpenLdacStartListener(WDFDEVICE device, OpenLdacListener *listener,
    PFNBTHPORT_INDICATION_CALLBACK callback, void *context) {
    if (listener->Handle != NULL || listener->Psm != 0) return STATUS_INVALID_DEVICE_STATE;
    BTH_DEVICE_INFO peer = {0};
    NTSTATUS status = PeerInfo(device, &peer);
    if (!NT_SUCCESS(status)) return status;
    BTH_PROFILE_DRIVER_INTERFACE *bluetooth = &listener->Bluetooth;
    status = WdfFdoQueryForInterface(device, &profileInterface, &bluetooth->Interface,
        sizeof(*bluetooth), BTHDDI_PROFILE_DRIVER_INTERFACE_VERSION_FOR_QI, NULL);
    if (!NT_SUCCESS(status)) return status;
    WdfObjectReference(device);
    listener->DeviceReferenced = TRUE;
    listener->Peer = peer.address;
    struct _BRB_PSM psm = {0};
    bluetooth->BthInitializeBrb((PBRB)&psm, BRB_REGISTER_PSM);
    psm.Psm = AvdtpPsm;
    status = Submit(WdfDeviceGetIoTarget(device), &psm, sizeof(psm));
    TraceOpen(device, 11, status);
    if (NT_SUCCESS(status)) {
        listener->Psm = psm.Psm;
        struct _BRB_L2CA_REGISTER_SERVER server = {0};
        bluetooth->BthInitializeBrb((PBRB)&server, BRB_L2CA_REGISTER_SERVER);
        server.BtAddress = peer.address;
        server.PSM = listener->Psm;
        server.IndicationCallback = callback;
        server.IndicationCallbackContext = context;
        server.ReferenceObject = WdfDeviceWdmGetDeviceObject(device);
        status = Submit(WdfDeviceGetIoTarget(device), &server, sizeof(server));
        TraceOpen(device, 12, status);
        if (NT_SUCCESS(status)) listener->Handle = server.ServerHandle;
    }
    if (!NT_SUCCESS(status)) OpenLdacStopListener(device, listener);
    return status;
}

NTSTATUS OpenLdacStopListener(WDFDEVICE device, OpenLdacListener *listener) {
    BTH_PROFILE_DRIVER_INTERFACE *bluetooth = &listener->Bluetooth;
    if (bluetooth->Interface.InterfaceDereference == NULL) return STATUS_SUCCESS;
    WDFIOTARGET target = WdfDeviceGetIoTarget(device);
    NTSTATUS status = STATUS_SUCCESS;
    if (listener->Handle != NULL) {
        struct _BRB_L2CA_UNREGISTER_SERVER server = {0};
        bluetooth->BthInitializeBrb((PBRB)&server, BRB_L2CA_UNREGISTER_SERVER);
        server.ServerHandle = listener->Handle;
        server.BtAddress = listener->Peer;
        server.Psm = listener->Psm;
        status = Submit(target, &server, sizeof(server));
        // Keep the callback context alive if cancellation did not establish
        // that the port has stopped calling us. A later stop can retry.
        if (!NT_SUCCESS(status)) return status;
        listener->Handle = NULL;
    }
    if (listener->Psm != 0) {
        struct _BRB_PSM psm = {0};
        bluetooth->BthInitializeBrb((PBRB)&psm, BRB_UNREGISTER_PSM);
        psm.Psm = listener->Psm;
        NTSTATUS released = Submit(target, &psm, sizeof(psm));
        if (!NT_SUCCESS(released)) return released;
        listener->Psm = 0;
    }
    BOOLEAN referenced = listener->DeviceReferenced;
    bluetooth->Interface.InterfaceDereference(bluetooth->Interface.Context);
    RtlZeroMemory(listener, sizeof(*listener));
    if (referenced) WdfObjectDereference(device);
    return status;
}

NTSTATUS OpenLdacRejectChannel(WDFDEVICE device, OpenLdacListener *listener,
    BTH_ADDR peer, L2CAP_CHANNEL_HANDLE incoming) {
    struct _BRB_L2CA_OPEN_ENHANCED_CHANNEL response = {0};
    listener->Bluetooth.BthInitializeBrb((PBRB)&response, BRB_L2CA_OPEN_ENHANCED_CHANNEL_RESPONSE);
    response.BtAddress = peer;
    response.ChannelHandle = incoming;
    response.Response = CONNECT_RSP_RESULT_NO_RESOURCES;
    return Submit(WdfDeviceGetIoTarget(device), &response, sizeof(response));
}

NTSTATUS OpenLdacGetLocalAddress(OpenLdacChannel *channel, BTH_ADDR *address) {
    if (channel->Handle == NULL) return STATUS_INVALID_DEVICE_STATE;
    struct _BRB_GET_LOCAL_BD_ADDR request = {0};
    channel->Bluetooth.BthInitializeBrb((PBRB)&request, BRB_HCI_GET_LOCAL_BD_ADDR);
    NTSTATUS status = Submit(channel->Target, &request, sizeof(request));
    if (!NT_SUCCESS(status)) return status;
    if (request.BtAddress == 0) return STATUS_DEVICE_PROTOCOL_ERROR;
    *address = request.BtAddress;
    return STATUS_SUCCESS;
}

static NTSTATUS Transfer(OpenLdacChannel *channel, void *packet, ULONG length, ULONG flags,
                         ULONG timeoutMs, ULONG *transferred) {
    if (channel->Handle == NULL) return STATUS_INVALID_DEVICE_STATE;
    if (InterlockedCompareExchange(&channel->Disconnected, 0, 0))
        return STATUS_CONNECTION_DISCONNECTED;

    struct _BRB_L2CA_ACL_TRANSFER transfer = {0};
    channel->Bluetooth.BthInitializeBrb((PBRB)&transfer, BRB_L2CA_ACL_TRANSFER);
    transfer.BtAddress = channel->Address;
    transfer.ChannelHandle = channel->Handle;
    transfer.Buffer = packet;
    transfer.BufferSize = length;
    transfer.TransferFlags = flags;
    transfer.Timeout = OpenLdacReadTimeout(timeoutMs);
    NTSTATUS status = Submit(channel->Target, &transfer, sizeof(transfer));
    if (status == STATUS_TIMEOUT) return STATUS_IO_TIMEOUT;
    if (status != STATUS_SUCCESS)
        return NT_SUCCESS(status) ? STATUS_DEVICE_PROTOCOL_ERROR : status;
    if (transfer.BufferSize > length || transfer.RemainingBufferSize != 0)
        return STATUS_DEVICE_PROTOCOL_ERROR;
    *transferred = transfer.BufferSize;
    return STATUS_SUCCESS;
}

NTSTATUS OpenLdacWritePacket(OpenLdacChannel *channel, void *packet, ULONG length) {
    if (length == 0 || length > channel->SendMtu) return STATUS_INVALID_BUFFER_SIZE;
    ULONG sent = 0;
    NTSTATUS status = Transfer(channel, packet, length, ACL_TRANSFER_DIRECTION_OUT, 0, &sent);
    if (NT_SUCCESS(status) && sent != length) return STATUS_DEVICE_PROTOCOL_ERROR;
    return status;
}

NTSTATUS OpenLdacReadPacket(OpenLdacChannel *channel, void *packet, ULONG capacity, ULONG timeoutMs, ULONG *received) {
    *received = 0;
    if (channel->ReceiveMtu == 0 || capacity < channel->ReceiveMtu) return STATUS_BUFFER_TOO_SMALL;
    // Preserve no bytes from the former input header or a short lower-driver transfer.
    RtlZeroMemory(packet, channel->ReceiveMtu);
    NTSTATUS status = Transfer(channel, packet, channel->ReceiveMtu,
        ACL_TRANSFER_DIRECTION_IN | ACL_SHORT_TRANSFER_OK | ACL_TRANSFER_TIMEOUT, timeoutMs, received);
    return status == STATUS_SUCCESS && *received == 0 ? STATUS_IO_TIMEOUT : status;
}

NTSTATUS OpenLdacCloseChannel(OpenLdacChannel *channel) {
    if (channel->Handle == NULL) return STATUS_SUCCESS;

    struct _BRB_L2CA_CLOSE_CHANNEL close = {0};
    BTH_PROFILE_DRIVER_INTERFACE *bluetooth = &channel->Bluetooth;
    bluetooth->BthInitializeBrb((PBRB)&close, BRB_L2CA_CLOSE_CHANNEL);
    close.BtAddress = channel->Address;
    close.ChannelHandle = channel->Handle;
    NTSTATUS status = WdfIoTargetGetState(channel->Target) == WdfIoTargetStarted
        ? Submit(channel->Target, &close, sizeof(close)) : STATUS_DEVICE_NOT_READY;
    TraceOpen(channel->Device, 15, status);
    if (!NT_SUCCESS(status) && status != STATUS_NO_SUCH_DEVICE && status != STATUS_DEVICE_REMOVED &&
        status != STATUS_DELETE_PENDING && status != STATUS_INVALID_HANDLE) {
        InterlockedExchange(&channel->Disconnected, TRUE);
        return status;
    }
    WDFDEVICE device = channel->Device;
    bluetooth->Interface.InterfaceDereference(bluetooth->Interface.Context);
    ClearChannel(channel);
    WdfObjectDereference(device);
    return status;
}
