#include <ntddk.h>
#include <initguid.h>
#include <portcls.h>
#include <ntiologc.h>

namespace {
constexpr ULONG PoolTag = 0x524c504f; // OPLR
constexpr ULONG RenderPin = 0;
constexpr ULONG WaveBridge = 1;
constexpr ULONG TopologyBridge = 0;
constexpr ULONG Channels = 2;
constexpr ULONG MaxBufferBytes = 1024 * 1024;
constexpr ULONGLONG TicksPerSecond = 10'000'000;
constexpr ULONGLONG MinimumNotificationPeriod = TicksPerSecond / 1000;

#ifdef OPENLDAC_TRACE_RENDER
PDRIVER_OBJECT TraceDriver;
volatile LONG TraceSeen[64] = {};
void TraceCall(ULONG step) {
    if (step >= RTL_NUMBER_OF(TraceSeen) ||
        InterlockedCompareExchange(&TraceSeen[step], 1, 0) != 0) return;
    auto *entry = static_cast<PIO_ERROR_LOG_PACKET>(
        IoAllocateErrorLogEntry(TraceDriver, sizeof(IO_ERROR_LOG_PACKET)));
    if (entry == nullptr) return;
    entry->ErrorCode = IO_ERR_DRIVER_ERROR;
    entry->UniqueErrorValue = step;
    entry->FinalStatus = STATUS_SUCCESS;
    entry->DumpDataSize = sizeof(ULONG);
    entry->DumpData[0] = step;
    IoWriteErrorLogEntry(entry);
}
#else
void TraceCall(ULONG) {}
#endif

void LogStartStatus(PVOID object, ULONG step, NTSTATUS status) {
    auto *entry = static_cast<PIO_ERROR_LOG_PACKET>(
        IoAllocateErrorLogEntry(object, sizeof(IO_ERROR_LOG_PACKET) + sizeof(NTSTATUS)));
    if (entry == nullptr) return;
    entry->ErrorCode = IO_ERR_DRIVER_ERROR;
    entry->UniqueErrorValue = step;
    entry->FinalStatus = status;
    entry->DumpDataSize = 2 * sizeof(ULONG);
    entry->DumpData[0] = step;
    entry->DumpData[1] = static_cast<ULONG>(status);
    IoWriteErrorLogEntry(entry);
}
template <class... Bytes>
constexpr GUID Guid(ULONG data1, USHORT data2, USHORT data3, Bytes... bytes) {
    return {data1, data2, data3, {static_cast<UCHAR>(bytes)...}};
}
constexpr GUID Audio = Guid(STATIC_KSDATAFORMAT_TYPE_AUDIO);
constexpr GUID Pcm = Guid(STATIC_KSDATAFORMAT_SUBTYPE_PCM);
constexpr GUID Analog = Guid(STATIC_KSDATAFORMAT_SUBTYPE_ANALOG);
constexpr GUID Wave = Guid(STATIC_KSDATAFORMAT_SPECIFIER_WAVEFORMATEX);
constexpr GUID None = Guid(STATIC_KSDATAFORMAT_SPECIFIER_NONE);

constexpr KSDATARANGE_AUDIO PcmRange(ULONG rate, ULONG bits) {
    return {{{sizeof(KSDATARANGE_AUDIO), 0, 0, 0, Audio, Pcm, Wave}},
            Channels, bits, bits, rate, rate};
}

const KSDATARANGE_AUDIO Formats[] = {
    PcmRange(48000, 24), PcmRange(48000, 16),
    PcmRange(44100, 24), PcmRange(44100, 16),
    PcmRange(96000, 24), PcmRange(96000, 16),
    PcmRange(88200, 24), PcmRange(88200, 16),
};
const PKSDATARANGE RenderRanges[] = {
    const_cast<PKSDATARANGE>(&Formats[0].DataRange), const_cast<PKSDATARANGE>(&Formats[1].DataRange),
    const_cast<PKSDATARANGE>(&Formats[2].DataRange), const_cast<PKSDATARANGE>(&Formats[3].DataRange),
    const_cast<PKSDATARANGE>(&Formats[4].DataRange), const_cast<PKSDATARANGE>(&Formats[5].DataRange),
    const_cast<PKSDATARANGE>(&Formats[6].DataRange), const_cast<PKSDATARANGE>(&Formats[7].DataRange),
};
KSDATARANGE BridgeRange = {{sizeof(KSDATARANGE), 0, 0, 0, Audio, Analog, None}};
const PKSDATARANGE BridgeRanges[] = {&BridgeRange};
const PCPIN_DESCRIPTOR WavePins[] = {
    {1, 1, 0, nullptr, {0, nullptr, 0, nullptr, RTL_NUMBER_OF(RenderRanges), RenderRanges,
                        KSPIN_DATAFLOW_IN, KSPIN_COMMUNICATION_SINK, &KSCATEGORY_AUDIO, nullptr, {0}}},
    {0, 0, 0, nullptr, {0, nullptr, 0, nullptr, RTL_NUMBER_OF(BridgeRanges), BridgeRanges,
                        KSPIN_DATAFLOW_OUT, KSPIN_COMMUNICATION_NONE, &KSCATEGORY_AUDIO, nullptr, {0}}},
};
const PCPIN_DESCRIPTOR TopologyPins[] = {
    {0, 0, 0, nullptr, {0, nullptr, 0, nullptr, RTL_NUMBER_OF(BridgeRanges), BridgeRanges,
                        KSPIN_DATAFLOW_IN, KSPIN_COMMUNICATION_NONE, &KSCATEGORY_AUDIO, nullptr, {0}}},
    {0, 0, 0, nullptr, {0, nullptr, 0, nullptr, RTL_NUMBER_OF(BridgeRanges), BridgeRanges,
                        KSPIN_DATAFLOW_OUT, KSPIN_COMMUNICATION_NONE, &KSNODETYPE_HEADPHONES, nullptr, {0}}},
};
const PCCONNECTION_DESCRIPTOR WaveConnection[] = {{PCFILTER_NODE, RenderPin, PCFILTER_NODE, WaveBridge}};
const PCCONNECTION_DESCRIPTOR TopologyConnection[] = {{PCFILTER_NODE, TopologyBridge, PCFILTER_NODE, 1}};
PCFILTER_DESCRIPTOR WaveFilter = {
    0, nullptr, sizeof(PCPIN_DESCRIPTOR), RTL_NUMBER_OF(WavePins), WavePins,
    0, 0, nullptr, RTL_NUMBER_OF(WaveConnection), WaveConnection, 0, nullptr,
};
PCFILTER_DESCRIPTOR TopologyFilter = {
    0, nullptr, sizeof(PCPIN_DESCRIPTOR), RTL_NUMBER_OF(TopologyPins), TopologyPins,
    0, 0, nullptr, RTL_NUMBER_OF(TopologyConnection), TopologyConnection, 0, nullptr,
};

bool Equal(REFGUID a, REFGUID b) {
    return RtlCompareMemory(&a, &b, sizeof(GUID)) == sizeof(GUID);
}

constexpr ULONGLONG CyclicPosition(ULONGLONG position, ULONGLONG elapsed,
    ULONG samplesPerSecond, ULONG block, ULONG bytes) {
    const ULONGLONG frames = (elapsed / TicksPerSecond) * samplesPerSecond
        + (elapsed % TicksPerSecond) * samplesPerSecond / TicksPerSecond;
    return (position + (frames % (bytes / block)) * block) % bytes;
}
static_assert(CyclicPosition(0, 100'000, 48'000, 4, 3840) == 1920);
static_assert(CyclicPosition(1920, 100'000, 48'000, 4, 3840) == 0);
static_assert(CyclicPosition(0, 100'000, 44'100, 6, 5292) == 2646);

bool ValidFormat(PKSDATAFORMAT format, ULONG &block, ULONG &byteRate) {
    if (format->FormatSize < sizeof(KSDATAFORMAT) + sizeof(WAVEFORMATEX) ||
        !Equal(format->MajorFormat, Audio) || !Equal(format->SubFormat, Pcm) ||
        !Equal(format->Specifier, Wave)) return false;
    const auto *pcm = reinterpret_cast<const WAVEFORMATEX *>(format + 1);
    if (pcm->wFormatTag == WAVE_FORMAT_EXTENSIBLE) {
        if (format->FormatSize < sizeof(KSDATAFORMAT_WAVEFORMATEXTENSIBLE) ||
            pcm->cbSize < sizeof(WAVEFORMATEXTENSIBLE) - sizeof(WAVEFORMATEX)) return false;
        const auto *ext = reinterpret_cast<const WAVEFORMATEXTENSIBLE *>(pcm);
        if (!Equal(ext->SubFormat, Pcm) || ext->Samples.wValidBitsPerSample != pcm->wBitsPerSample ||
            ext->dwChannelMask != (SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT)) return false;
    } else if (pcm->wFormatTag != WAVE_FORMAT_PCM) {
        return false;
    }
    for (const auto &supported : Formats) {
        if (pcm->nSamplesPerSec != supported.MinimumSampleFrequency ||
            pcm->wBitsPerSample != supported.MinimumBitsPerSample) continue;
        block = Channels * pcm->wBitsPerSample / 8;
        byteRate = pcm->nSamplesPerSec * block;
        return pcm->nChannels == Channels && pcm->nBlockAlign == block &&
               pcm->nAvgBytesPerSec == byteRate;
    }
    return false;
}

template <class Interface>
class ReferenceCounted : public Interface {
public:
    ULONG STDMETHODCALLTYPE AddRef() override { return InterlockedIncrement(&references_); }
    ULONG STDMETHODCALLTYPE Release() override {
        const auto count = InterlockedDecrement(&references_);
        if (count == 0) Dispose();
        return count;
    }
    static void *operator new(size_t bytes, void *address) noexcept {
        UNREFERENCED_PARAMETER(bytes);
        return address;
    }
protected:
    NTSTATUS Query(REFIID iid, REFIID concrete, void **out) {
        *out = nullptr;
        if (!Equal(iid, IID_IUnknown) && !Equal(iid, concrete)) return STATUS_NOINTERFACE;
        return Expose(out);
    }
    NTSTATUS Expose(void **out) {
        *out = static_cast<Interface *>(this);
        AddRef();
        return STATUS_SUCCESS;
    }
private:
    virtual void Dispose() = 0;
    volatile LONG references_ = 1;
};

class RenderStream final : public ReferenceCounted<IMiniportWaveRTStreamNotification> {
public:
    RenderStream(PPORTWAVERTSTREAM port, ULONG block, ULONG byteRate)
        : port_(port), block_(block), byteRate_(byteRate) {
        KeInitializeSpinLock(&lock_);
    }

    bool Initialize() {
        TraceCall(10);
        timer_ = ExAllocateTimer(Tick, this, EX_TIMER_HIGH_RESOLUTION);
        TraceCall(11);
        return timer_ != nullptr;
    }

    NTSTATUS STDMETHODCALLTYPE QueryInterface(REFIID iid, void **out) override {
        if (Equal(iid, IID_IMiniportWaveRTStream)) return Expose(out);
        return Query(iid, IID_IMiniportWaveRTStreamNotification, out);
    }

    NTSTATUS STDMETHODCALLTYPE SetFormat(PKSDATAFORMAT format) override {
        ULONG block, byteRate;
        if (!ValidFormat(format, block, byteRate)) return STATUS_NO_MATCH;
        // A format change requires a new stream and its own cyclic buffer.
        return block == block_ && byteRate == byteRate_ ? STATUS_SUCCESS : STATUS_NO_MATCH;
    }

    NTSTATUS STDMETHODCALLTYPE SetState(KSSTATE state) override {
        TraceCall(12 + static_cast<ULONG>(state));
        if (state < KSSTATE_STOP || state > KSSTATE_RUN) return STATUS_INVALID_PARAMETER;
        KIRQL irql;
        KeAcquireSpinLock(&lock_, &irql);
        if (state != state_) {
            if (state_ == KSSTATE_RUN) {
                position_ = Position(Now());
                ExCancelTimer(timer_, nullptr);
            }
            state_ = state;
            if (state == KSSTATE_STOP) position_ = 0;
            if (state == KSSTATE_RUN) {
                started_ = Now();
                if (period_ != 0) ExSetTimer(timer_, -period_, period_, nullptr);
            }
        }
        KeReleaseSpinLock(&lock_, irql);
        TraceCall(16 + static_cast<ULONG>(state));
        return STATUS_SUCCESS;
    }

    NTSTATUS STDMETHODCALLTYPE GetPosition(PKSAUDIO_POSITION position) override {
        TraceCall(20);
        KIRQL irql;
        KeAcquireSpinLock(&lock_, &irql);
        position->PlayOffset = Position(Now());
        // With no hardware FIFO the next writable position is the play position.
        position->WriteOffset = position->PlayOffset;
        KeReleaseSpinLock(&lock_, irql);
        TraceCall(21);
        return STATUS_SUCCESS;
    }

    NTSTATUS STDMETHODCALLTYPE AllocateAudioBuffer(ULONG requested, PMDL *mdl, ULONG *actual,
                                                   ULONG *offset, MEMORY_CACHING_TYPE *cache) override {
        return AllocateBufferWithNotification(0, requested, mdl, actual, offset, cache);
    }

    NTSTATUS STDMETHODCALLTYPE AllocateBufferWithNotification(ULONG notifications, ULONG requested,
        PMDL *mdl, ULONG *actual, ULONG *offset, MEMORY_CACHING_TYPE *cache) override {
        TraceCall(22);
        if (requested > MaxBufferBytes || notifications > 256) return STATUS_INVALID_PARAMETER;
        const ULONG alignment = block_ * (notifications == 0 ? 1 : notifications);
        const ULONG bytes = requested - requested % alignment;
        if (bytes == 0) return STATUS_INVALID_PARAMETER;
        const ULONGLONG period = notifications == 0 ? 0 :
            TicksPerSecond * (bytes / notifications) / byteRate_;
        if (notifications != 0 && period < MinimumNotificationPeriod)
            return STATUS_INVALID_PARAMETER;
        PHYSICAL_ADDRESS highest;
        highest.QuadPart = MAXULONG;
        PMDL memory = port_->AllocatePagesForMdl(highest, bytes);
        TraceCall(23);
        if (memory == nullptr) return STATUS_INSUFFICIENT_RESOURCES;
        if (MmGetMdlByteCount(memory) < bytes || MmGetMdlByteOffset(memory) != 0) {
            port_->FreePagesFromMdl(memory);
            return STATUS_INSUFFICIENT_RESOURCES;
        }
        PVOID mapped = port_->MapAllocatedPages(memory, MmCached);
        TraceCall(24);
        if (mapped == nullptr) {
            port_->FreePagesFromMdl(memory);
            return STATUS_INSUFFICIENT_RESOURCES;
        }
        RtlZeroMemory(mapped, MmGetMdlByteCount(memory));
        KIRQL irql;
        KeAcquireSpinLock(&lock_, &irql);
        const bool available = bytes_ == 0 && state_ != KSSTATE_RUN;
        if (available) {
            bytes_ = bytes;
            period_ = static_cast<LONGLONG>(period);
            mapping_ = mapped;
        }
        KeReleaseSpinLock(&lock_, irql);
        if (!available) {
            port_->UnmapAllocatedPages(mapped, memory);
            port_->FreePagesFromMdl(memory);
            return STATUS_DEVICE_BUSY;
        }
        *mdl = memory;
        *actual = bytes;
        *offset = 0;
        *cache = MmCached;
        TraceCall(26);
        return STATUS_SUCCESS;
    }

    void STDMETHODCALLTYPE FreeAudioBuffer(PMDL mdl, ULONG bytes) override {
        FreeBufferWithNotification(mdl, bytes);
    }

    void STDMETHODCALLTYPE FreeBufferWithNotification(PMDL mdl, ULONG) override {
        TraceCall(27);
        if (mdl == nullptr) return;
        SetState(KSSTATE_STOP);
        KIRQL irql;
        KeAcquireSpinLock(&lock_, &irql);
        bytes_ = 0;
        period_ = 0;
        PVOID mapping = mapping_;
        mapping_ = nullptr;
        KeReleaseSpinLock(&lock_, irql);
        if (mapping != nullptr) port_->UnmapAllocatedPages(mapping, mdl);
        port_->FreePagesFromMdl(mdl);
        TraceCall(28);
    }

    NTSTATUS STDMETHODCALLTYPE RegisterNotificationEvent(PKEVENT event) override {
        TraceCall(29);
        ObReferenceObject(event);
        KIRQL irql;
        KeAcquireSpinLock(&lock_, &irql);
        const bool available = event_ == nullptr;
        if (available) event_ = event;
        KeReleaseSpinLock(&lock_, irql);
        if (!available) ObDereferenceObject(event);
        return available ? STATUS_SUCCESS : STATUS_DEVICE_BUSY;
    }

    NTSTATUS STDMETHODCALLTYPE UnregisterNotificationEvent(PKEVENT event) override {
        TraceCall(30);
        KIRQL irql;
        KeAcquireSpinLock(&lock_, &irql);
        const bool registered = event_ == event;
        if (registered) event_ = nullptr;
        KeReleaseSpinLock(&lock_, irql);
        if (registered) ObDereferenceObject(event);
        return registered ? STATUS_SUCCESS : STATUS_NOT_FOUND;
    }

    void STDMETHODCALLTYPE GetHWLatency(KSRTAUDIO_HWLATENCY *latency) override {
        *latency = {};
    }
    NTSTATUS STDMETHODCALLTYPE GetPositionRegister(KSRTAUDIO_HWREGISTER *) override {
        return STATUS_NOT_SUPPORTED;
    }
    NTSTATUS STDMETHODCALLTYPE GetClockRegister(KSRTAUDIO_HWREGISTER *) override {
        return STATUS_NOT_SUPPORTED;
    }

private:
    void Dispose() override {
        TraceCall(31);
        if (timer_ != nullptr) ExDeleteTimer(timer_, TRUE, TRUE, nullptr);
        TraceCall(32);
        if (event_ != nullptr) ObDereferenceObject(event_);
        this->~RenderStream();
        ExFreePoolWithTag(this, PoolTag);
    }

    static ULONGLONG Now() {
        ULONG64 perfCounter;
        return KeQueryInterruptTimePrecise(&perfCounter);
    }

    ULONGLONG Position(ULONGLONG now) const {
        if (state_ != KSSTATE_RUN || bytes_ == 0) return position_;
        return CyclicPosition(position_, now - started_, byteRate_ / block_, block_, bytes_);
    }

    static void Tick(PEX_TIMER, void *context) {
        auto *stream = static_cast<RenderStream *>(context);
        KIRQL irql;
        KeAcquireSpinLock(&stream->lock_, &irql);
        if (stream->state_ == KSSTATE_RUN && stream->event_ != nullptr)
            KeSetEvent(stream->event_, IO_NO_INCREMENT, FALSE);
        KeReleaseSpinLock(&stream->lock_, irql);
    }

    // PortCls owns this interface for the lifetime of its miniport stream.
    const PPORTWAVERTSTREAM port_;
    const ULONG block_;
    const ULONG byteRate_;
    KSPIN_LOCK lock_{};
    PEX_TIMER timer_ = nullptr;
    PKEVENT event_ = nullptr;
    KSSTATE state_ = KSSTATE_STOP;
    ULONG bytes_ = 0;
    PVOID mapping_ = nullptr;
    LONGLONG period_ = 0;
    ULONGLONG started_ = 0;
    ULONGLONG position_ = 0;
};

class RenderMiniport final : public ReferenceCounted<IMiniportWaveRT> {
public:
    NTSTATUS STDMETHODCALLTYPE QueryInterface(REFIID iid, void **out) override {
        if (Equal(iid, IID_IMiniport)) return Expose(out);
        return Query(iid, IID_IMiniportWaveRT, out);
    }
    NTSTATUS STDMETHODCALLTYPE Init(PUNKNOWN, PRESOURCELIST, PPORTWAVERT) override {
        TraceCall(3);
        return STATUS_SUCCESS;
    }
    NTSTATUS STDMETHODCALLTYPE GetDescription(PPCFILTER_DESCRIPTOR *description) override {
        TraceCall(4);
        *description = &WaveFilter;
        return STATUS_SUCCESS;
    }
    NTSTATUS STDMETHODCALLTYPE GetDeviceDescription(PDEVICE_DESCRIPTION description) override {
        TraceCall(5);
        *description = {};
        description->Version = DEVICE_DESCRIPTION_VERSION;
        description->Master = TRUE;
        description->ScatterGather = TRUE;
        description->Dma32BitAddresses = TRUE;
        description->InterfaceType = PCIBus;
        description->MaximumLength = MaxBufferBytes;
        return STATUS_SUCCESS;
    }
    NTSTATUS STDMETHODCALLTYPE DataRangeIntersection(ULONG pin, PKSDATARANGE requested,
        PKSDATARANGE offered, ULONG bytes, void *out, PULONG written) override {
        TraceCall(6);
        if (pin != RenderPin || requested->FormatSize < sizeof(KSDATARANGE_AUDIO) ||
            offered->FormatSize < sizeof(KSDATARANGE_AUDIO)) return STATUS_NOT_IMPLEMENTED;
        const auto *client = reinterpret_cast<const KSDATARANGE_AUDIO *>(requested);
        const auto *local = reinterpret_cast<const KSDATARANGE_AUDIO *>(offered);
        const auto rate = local->MinimumSampleFrequency;
        const auto bits = local->MinimumBitsPerSample;
        if (client->MaximumChannels < Channels ||
            rate < client->MinimumSampleFrequency || rate > client->MaximumSampleFrequency ||
            bits < client->MinimumBitsPerSample || bits > client->MaximumBitsPerSample)
            return STATUS_NO_MATCH;
        *written = sizeof(KSDATAFORMAT_WAVEFORMATEXTENSIBLE);
        if (bytes == 0) return STATUS_BUFFER_OVERFLOW;
        if (bytes < *written) return STATUS_BUFFER_TOO_SMALL;
        auto *result = static_cast<PKSDATAFORMAT_WAVEFORMATEXTENSIBLE>(out);
        *result = {};
        const auto block = static_cast<USHORT>(Channels * bits / 8);
        result->DataFormat = {{*written, 0, block, 0, Audio, Pcm, Wave}};
        auto &pcm = result->WaveFormatExt;
        pcm.Format = {WAVE_FORMAT_EXTENSIBLE, Channels, rate, rate * block, block,
                      static_cast<USHORT>(bits), sizeof(pcm) - sizeof(WAVEFORMATEX)};
        pcm.Samples.wValidBitsPerSample = static_cast<USHORT>(bits);
        pcm.dwChannelMask = SPEAKER_FRONT_LEFT | SPEAKER_FRONT_RIGHT;
        pcm.SubFormat = Pcm;
        return STATUS_SUCCESS;
    }
    NTSTATUS STDMETHODCALLTYPE NewStream(PMINIPORTWAVERTSTREAM *out, PPORTWAVERTSTREAM port,
        ULONG pin, BOOLEAN capture, PKSDATAFORMAT format) override {
        TraceCall(7);
        *out = nullptr;
        ULONG block, byteRate;
        if (pin != RenderPin || capture || !ValidFormat(format, block, byteRate)) return STATUS_NO_MATCH;
        void *memory = ExAllocatePool2(POOL_FLAG_NON_PAGED, sizeof(RenderStream), PoolTag);
        if (memory == nullptr) return STATUS_INSUFFICIENT_RESOURCES;
        auto *stream = new (memory) RenderStream(port, block, byteRate);
        if (!stream->Initialize()) {
            stream->Release();
            return STATUS_INSUFFICIENT_RESOURCES;
        }
        *out = stream;
        TraceCall(8);
        return STATUS_SUCCESS;
    }
private:
    void Dispose() override {
        this->~RenderMiniport();
        ExFreePoolWithTag(this, PoolTag);
    }
};

class RenderTopology final : public ReferenceCounted<IMiniportTopology> {
public:
    NTSTATUS STDMETHODCALLTYPE QueryInterface(REFIID iid, void **out) override {
        if (Equal(iid, IID_IMiniport)) return Expose(out);
        return Query(iid, IID_IMiniportTopology, out);
    }
    NTSTATUS STDMETHODCALLTYPE Init(PUNKNOWN, PRESOURCELIST, PPORTTOPOLOGY) override {
        TraceCall(33);
        return STATUS_SUCCESS;
    }
    NTSTATUS STDMETHODCALLTYPE GetDescription(PPCFILTER_DESCRIPTOR *description) override {
        TraceCall(34);
        *description = &TopologyFilter;
        return STATUS_SUCCESS;
    }
    NTSTATUS STDMETHODCALLTYPE DataRangeIntersection(ULONG, PKSDATARANGE, PKSDATARANGE,
        ULONG, void *, PULONG) override {
        return STATUS_NOT_IMPLEMENTED;
    }
private:
    void Dispose() override {
        this->~RenderTopology();
        ExFreePoolWithTag(this, PoolTag);
    }
};

template <class Miniport>
NTSTATUS RegisterPort(PDEVICE_OBJECT device, PIRP irp, PRESOURCELIST resources,
    const GUID &type, PWSTR name, PPORT *port) {
    NTSTATUS status = PcNewPort(port, type);
    if (!NT_SUCCESS(status)) return status;
    void *memory = ExAllocatePool2(POOL_FLAG_NON_PAGED, sizeof(Miniport), PoolTag);
    if (memory == nullptr) return STATUS_INSUFFICIENT_RESOURCES;
    auto *miniport = new (memory) Miniport;
    status = (*port)->Init(device, irp, miniport, nullptr, resources);
    if (NT_SUCCESS(status)) status = PcRegisterSubdevice(device, name, *port);
    miniport->Release();
    return status;
}

NTSTATUS StartDevice(PDEVICE_OBJECT device, PIRP irp, PRESOURCELIST resources) {
    static WCHAR waveName[] = L"OpenLdacWave";
    static WCHAR topologyName[] = L"OpenLdacTopology";
    PPORT wave = nullptr;
    PPORT topology = nullptr;
    NTSTATUS status = RegisterPort<RenderMiniport>(device, irp, resources, CLSID_PortWaveRT, waveName, &wave);
    if (NT_SUCCESS(status))
        status = RegisterPort<RenderTopology>(device, irp, resources, CLSID_PortTopology, topologyName, &topology);
    if (NT_SUCCESS(status))
        status = PcRegisterPhysicalConnection(device, wave, WaveBridge, topology, TopologyBridge);
    if (topology != nullptr) topology->Release();
    if (wave != nullptr) wave->Release();
    if (!NT_SUCCESS(status)) LogStartStatus(device, 3, status);
    return status;
}

NTSTATUS AddDevice(PDRIVER_OBJECT driver, PDEVICE_OBJECT pdo) {
    NTSTATUS status = PcAddAdapterDevice(driver, pdo, StartDevice, 2, 0);
    if (!NT_SUCCESS(status)) LogStartStatus(driver, 2, status);
    return status;
}
}

extern "C" DRIVER_INITIALIZE DriverEntry;
extern "C" NTSTATUS DriverEntry(PDRIVER_OBJECT driver, PUNICODE_STRING path) {
#ifdef OPENLDAC_TRACE_RENDER
    TraceDriver = driver;
#endif
    TraceCall(0);
    NTSTATUS status = PcInitializeAdapterDriver(driver, path, AddDevice);
    TraceCall(1);
    if (!NT_SUCCESS(status)) LogStartStatus(driver, 1, status);
    return status;
}
