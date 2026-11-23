#include "avdtp_transport.h"

static const GUID profileInterface = {
    0x94a59aa8, 0x4383, 0x4286, {0xaa, 0x4f, 0x34, 0xa1, 0x60, 0xf4, 0, 4}
};

enum { AvdtpPsm = 0x19, RequestTimeoutMs = 10000 };

static NTSTATUS Submit(WDFIOTARGET target, void *brb, ULONG size) {
    WDF_MEMORY_DESCRIPTOR argument;
    WDF_REQUEST_SEND_OPTIONS options;
    WDF_MEMORY_DESCRIPTOR_INIT_BUFFER(&argument, brb, size);
    WDF_REQUEST_SEND_OPTIONS_INIT(&options, WDF_REQUEST_SEND_OPTION_TIMEOUT);
    WDF_REQUEST_SEND_OPTIONS_SET_TIMEOUT(&options, WDF_REL_TIMEOUT_IN_MS(RequestTimeoutMs));
    return WdfIoTargetSendInternalIoctlOthersSynchronously(
        target, NULL, IOCTL_INTERNAL_BTH_SUBMIT_BRB, &argument, NULL, NULL, &options, NULL);
}

NTSTATUS OpenLdacOpenChannel(WDFDEVICE device, OpenLdacChannel *channel) {
    if (channel->Handle != NULL) return STATUS_INVALID_DEVICE_STATE;

    WDFIOTARGET target = WdfDeviceGetIoTarget(device);
    BTH_DEVICE_INFO peer = {0};
    WDF_MEMORY_DESCRIPTOR output;
    WDF_REQUEST_SEND_OPTIONS options;
    WDF_MEMORY_DESCRIPTOR_INIT_BUFFER(&output, &peer, sizeof(peer));
    WDF_REQUEST_SEND_OPTIONS_INIT(&options, WDF_REQUEST_SEND_OPTION_TIMEOUT);
    WDF_REQUEST_SEND_OPTIONS_SET_TIMEOUT(&options, WDF_REL_TIMEOUT_IN_MS(RequestTimeoutMs));
    ULONG_PTR returned = 0;
    NTSTATUS status = WdfIoTargetSendInternalIoctlSynchronously(
        target, NULL, IOCTL_INTERNAL_BTHENUM_GET_DEVINFO, NULL, &output, &options, &returned);
    if (!NT_SUCCESS(status)) return status;
    if (returned < sizeof(peer) || (peer.flags & BDIF_ADDRESS) == 0 || peer.address == 0)
        return STATUS_DEVICE_PROTOCOL_ERROR;
    if ((peer.flags & BDIF_PAIRED) == 0) return STATUS_ACCESS_DENIED;

    BTH_PROFILE_DRIVER_INTERFACE *bluetooth = &channel->Bluetooth;
    status = WdfFdoQueryForInterface(device, &profileInterface, &bluetooth->Interface,
                                    sizeof(*bluetooth), BTHDDI_PROFILE_DRIVER_INTERFACE_VERSION_FOR_QI, NULL);
    if (!NT_SUCCESS(status)) return status;

    struct _BRB_L2CA_OPEN_CHANNEL open = {0};
    bluetooth->BthInitializeBrb((PBRB)&open, BRB_L2CA_OPEN_CHANNEL);
    open.BtAddress = peer.address;
    open.Psm = AvdtpPsm;
    open.ChannelFlags = CF_LINK_AUTHENTICATED | CF_LINK_ENCRYPTED | CF_LINK_SUPPRESS_PIN;
    open.ConfigOut.Flags = CFG_MTU;
    open.ConfigOut.Mtu.Min = L2CAP_MIN_MTU;
    open.ConfigOut.Mtu.Max = L2CAP_DEFAULT_MTU;
    open.ConfigOut.Mtu.Preferred = L2CAP_DEFAULT_MTU;
    open.ConfigIn.Flags = CFG_MTU;
    open.ConfigIn.Mtu = open.ConfigOut.Mtu;
    open.IncomingQueueDepth = 8;

    status = Submit(target, &open, sizeof(open));
    if (!NT_SUCCESS(status) || open.ChannelHandle == NULL) {
        bluetooth->Interface.InterfaceDereference(bluetooth->Interface.Context);
        RtlZeroMemory(channel, sizeof(*channel));
        return NT_SUCCESS(status) ? STATUS_DEVICE_PROTOCOL_ERROR : status;
    }
    channel->Target = target;
    channel->Address = peer.address;
    channel->Handle = open.ChannelHandle;
    channel->SendMtu = open.OutResults.Params.Mtu;
    channel->ReceiveMtu = open.InResults.Params.Mtu;
    if (channel->SendMtu < L2CAP_MIN_MTU || channel->SendMtu > L2CAP_DEFAULT_MTU ||
        channel->ReceiveMtu < L2CAP_MIN_MTU || channel->ReceiveMtu > L2CAP_DEFAULT_MTU) {
        OpenLdacCloseChannel(channel);
        return STATUS_DEVICE_PROTOCOL_ERROR;
    }
    return STATUS_SUCCESS;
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

    struct _BRB_L2CA_ACL_TRANSFER transfer = {0};
    channel->Bluetooth.BthInitializeBrb((PBRB)&transfer, BRB_L2CA_ACL_TRANSFER);
    transfer.BtAddress = channel->Address;
    transfer.ChannelHandle = channel->Handle;
    transfer.Buffer = packet;
    transfer.BufferSize = length;
    transfer.TransferFlags = flags;
    transfer.Timeout = timeoutMs;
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
    bluetooth->Interface.InterfaceDereference(bluetooth->Interface.Context);
    RtlZeroMemory(channel, sizeof(*channel));
    return status;
}
