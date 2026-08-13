use super::{Transport, TransportError};
use std::{
    ffi::c_void,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Devices::{
        DeviceAndDriverInstallation::{
            DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA,
            SP_DEVICE_INTERFACE_DETAIL_DATA_W, SetupDiDestroyDeviceInfoList,
            SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
        },
        Usb::{
            PIPE_TRANSFER_TIMEOUT, RAW_IO, WinUsb_AbortPipe, WinUsb_Free,
            WinUsb_GetOverlappedResult, WinUsb_Initialize, WinUsb_ReadPipe, WinUsb_SetPipePolicy,
            WinUsb_WritePipe,
        },
    },
    Foundation::{CloseHandle, ERROR_IO_PENDING, GetLastError, HANDLE, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_OVERLAPPED, FILE_GENERIC_READ,
        FILE_GENERIC_WRITE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    },
    System::{
        IO::OVERLAPPED,
        Threading::{CreateEventW, ResetEvent},
    },
};
use windows_sys::core::GUID;

pub(crate) const INTERFACE_GUIDS: [GUID; 2] = [
    GUID {
        data1: 0x8d8e9a10,
        data2: 0x7a6b,
        data3: 0x4c8e,
        data4: [0xa5, 0x23, 0x22, 0xbd, 0x2a, 0x8b, 0xc9, 0x0f],
    },
    GUID {
        data1: 0x13eb360b,
        data2: 0xbc1e,
        data3: 0x46cb,
        data4: [0xac, 0x8b, 0xef, 0x3d, 0xa4, 0x7b, 0x40, 0x62],
    },
];

/// True when at least one QKFlash WinUSB interface is currently enumerated.
pub fn programmer_present() -> bool {
    INTERFACE_GUIDS.iter().any(interface_enumerated)
}

fn interface_enumerated(guid: &GUID) -> bool {
    let devices = unsafe {
        SetupDiGetClassDevsW(
            guid,
            null(),
            null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        )
    };
    if devices == -1isize {
        return false;
    }
    let mut data: SP_DEVICE_INTERFACE_DATA = unsafe { zeroed() };
    data.cbSize = size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
    let present =
        unsafe { SetupDiEnumDeviceInterfaces(devices, null_mut(), guid, 0, &mut data) } != 0;
    unsafe {
        SetupDiDestroyDeviceInfoList(devices);
    }
    present
}

pub struct WinUsbTransport {
    device: HANDLE,
    interface: *mut c_void,
    events: [HANDLE; MAX_BATCH_TRANSFERS],
    /// Current `RAW_IO` state for OUT, OUT2, and IN, in that order.
    raw_io: [bool; 3],
    /// Next bulk OUT pipe for stream uploads. Command frames go to EP1 and
    /// reset this so a new stream always starts on the first endpoint.
    stream_out_toggle: u8,
}

const MAX_BATCH_TRANSFERS: usize = 4;

/// High-speed bulk endpoints use 512-byte packets. A full-speed fallback uses
/// 64, which also divides this value, so it is a safe alignment test for both.
const BULK_PACKET_SIZE: usize = 512;

const PIPE_OUT: u8 = 0x01;
const PIPE_OUT2: u8 = 0x02;
const PIPE_IN: u8 = 0x81;

struct PendingTransfer {
    overlapped: OVERLAPPED,
    buffer: *mut u8,
    expected: u32,
    transferred: u32,
    pipe: u8,
}

unsafe impl Send for WinUsbTransport {}

impl WinUsbTransport {
    pub fn new() -> Self {
        Self {
            device: null_mut(),
            interface: null_mut(),
            events: [null_mut(); MAX_BATCH_TRANSFERS],
            raw_io: [false; 3],
            stream_out_toggle: 0,
        }
    }

    fn raw_io_slot(pipe: u8) -> usize {
        match pipe {
            PIPE_OUT => 0,
            PIPE_OUT2 => 1,
            _ => 2,
        }
    }

    fn last_error(context: &'static str) -> TransportError {
        TransportError::Windows {
            code: unsafe { GetLastError() },
            context,
        }
    }

    unsafe fn try_guid(&mut self, guid: &GUID) -> Result<bool, TransportError> {
        let devices = unsafe {
            SetupDiGetClassDevsW(
                guid,
                null(),
                null_mut(),
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            )
        };
        if devices == -1isize {
            return Ok(false);
        }
        let mut found = false;
        let mut index = 0;
        loop {
            let mut interface_data: SP_DEVICE_INTERFACE_DATA = unsafe { zeroed() };
            interface_data.cbSize = size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
            if unsafe {
                SetupDiEnumDeviceInterfaces(devices, null_mut(), guid, index, &mut interface_data)
            } == 0
            {
                break;
            }
            let mut required = 0;
            unsafe {
                SetupDiGetDeviceInterfaceDetailW(
                    devices,
                    &interface_data,
                    null_mut(),
                    0,
                    &mut required,
                    null_mut(),
                )
            };
            if required == 0 {
                index += 1;
                continue;
            }
            let mut storage = vec![0u8; required as usize];
            let detail = storage.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            unsafe {
                (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            }
            if unsafe {
                SetupDiGetDeviceInterfaceDetailW(
                    devices,
                    &interface_data,
                    detail,
                    required,
                    null_mut(),
                    null_mut(),
                )
            } == 0
            {
                index += 1;
                continue;
            }
            let device = unsafe {
                CreateFileW(
                    (*detail).DevicePath.as_ptr(),
                    FILE_GENERIC_READ | FILE_GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    null(),
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OVERLAPPED,
                    null_mut(),
                )
            };
            if device == INVALID_HANDLE_VALUE {
                index += 1;
                continue;
            }
            let mut interface = null_mut();
            if unsafe { WinUsb_Initialize(device, &mut interface) } == 0 {
                unsafe {
                    CloseHandle(device);
                }
                index += 1;
                continue;
            }
            let timeout: u32 = 30_000;
            unsafe {
                WinUsb_SetPipePolicy(
                    interface,
                    PIPE_OUT,
                    PIPE_TRANSFER_TIMEOUT,
                    4,
                    &timeout as *const _ as *mut c_void,
                );
                WinUsb_SetPipePolicy(
                    interface,
                    PIPE_OUT2,
                    PIPE_TRANSFER_TIMEOUT,
                    4,
                    &timeout as *const _ as *mut c_void,
                );
                WinUsb_SetPipePolicy(
                    interface,
                    PIPE_IN,
                    PIPE_TRANSFER_TIMEOUT,
                    4,
                    &timeout as *const _ as *mut c_void,
                );
            }
            self.device = device;
            self.interface = interface;
            // A freshly opened interface starts with the default policies.
            self.raw_io = [false; 3];
            self.stream_out_toggle = 0;
            self.drain_stale_input();
            found = true;
            break;
        }
        unsafe {
            SetupDiDestroyDeviceInfoList(devices);
        }
        Ok(found)
    }

    /// WinUSB's default bulk path runs every request through the driver's own
    /// buffering and error recovery, which costs a few percent of high-speed
    /// bandwidth. `RAW_IO` hands requests straight to the host controller, but
    /// then every transfer on the pipe must be a whole number of packets, so
    /// it is armed per transfer from the sizes actually being submitted rather
    /// than left on for the life of the pipe. Command frames and trailing
    /// partial chunks turn it back off.
    fn apply_raw_io(&mut self, pipe: u8, enabled: bool) {
        let slot = Self::raw_io_slot(pipe);
        if self.raw_io[slot] == enabled {
            return;
        }
        let value = u8::from(enabled);
        unsafe {
            WinUsb_SetPipePolicy(
                self.interface,
                pipe,
                RAW_IO,
                1,
                &value as *const _ as *mut c_void,
            );
        }
        self.raw_io[slot] = enabled;
    }

    fn set_read_timeout(&self, milliseconds: u32) {
        unsafe {
            WinUsb_SetPipePolicy(
                self.interface,
                0x81,
                PIPE_TRANSFER_TIMEOUT,
                4,
                &milliseconds as *const _ as *mut c_void,
            );
        }
    }

    /// Discard bulk IN data left over from a stream that was interrupted
    /// before the device finished sending it.
    ///
    /// A device in that state is still waiting to hand over the rest of the
    /// stream and has not re-armed its OUT endpoint, so every command frame a
    /// new session writes would time out. Reading the leftovers lets the
    /// device retire the stream and start listening for commands again, which
    /// otherwise takes a physical replug. The bound covers the largest stream
    /// chunk the protocol allows.
    fn drain_stale_input(&mut self) {
        const DRAIN_TIMEOUT_MS: u32 = 100;
        const MAX_DRAINED: usize = 2 * 1024 * 1024;

        self.apply_raw_io(PIPE_IN, false);
        self.set_read_timeout(DRAIN_TIMEOUT_MS);
        let mut scratch = vec![0u8; 64 * 1024];
        let mut drained = 0usize;
        while drained < MAX_DRAINED {
            let mut read = 0u32;
            let ok = unsafe {
                WinUsb_ReadPipe(
                    self.interface,
                    PIPE_IN,
                    scratch.as_mut_ptr(),
                    scratch.len() as u32,
                    &mut read,
                    null_mut(),
                )
            };
            if ok == 0 || read == 0 {
                break;
            }
            drained += read as usize;
        }
        if drained != 0 {
            unsafe {
                WinUsb_AbortPipe(self.interface, PIPE_IN);
            }
        }
        self.set_read_timeout(30_000);
    }

    fn event_for(&mut self, index: usize) -> Result<HANDLE, TransportError> {
        if self.events[index].is_null() {
            let event = unsafe { CreateEventW(null(), 1, 0, null()) };
            if event.is_null() {
                return Err(Self::last_error("create overlapped event failed"));
            }
            self.events[index] = event;
        }
        unsafe {
            ResetEvent(self.events[index]);
        }
        Ok(self.events[index])
    }

    fn submit_batch(
        &mut self,
        pipes: &[u8],
        buffers: &[(*const u8, usize)],
        mutable: bool,
    ) -> Result<Vec<Box<PendingTransfer>>, TransportError> {
        debug_assert_eq!(pipes.len(), buffers.len());
        let mut pending = Vec::with_capacity(buffers.len());
        for (index, (buffer, length)) in buffers.iter().enumerate() {
            let pipe = pipes[index];
            if *length == 0 || *length > u32::MAX as usize {
                self.cancel_pending(&mut pending);
                return Err(TransportError::EmptyTransfer);
            }
            let event = match self.event_for(index) {
                Ok(event) => event,
                Err(error) => {
                    self.cancel_pending(&mut pending);
                    return Err(error);
                }
            };
            // The OVERLAPPED address must remain stable until completion. A
            // stack-local value would be moved/dropped as soon as this loop
            // iteration ends, which causes sporadic empty transfers.
            pending.push(Box::new(PendingTransfer {
                overlapped: OVERLAPPED::default(),
                buffer: *buffer as *mut u8,
                expected: *length as u32,
                transferred: 0,
                pipe,
            }));
            let transfer = pending.last_mut().expect("just-pushed transfer");
            transfer.overlapped.hEvent = event;
            let started = if mutable {
                unsafe {
                    WinUsb_ReadPipe(
                        self.interface,
                        pipe,
                        *buffer as *mut u8,
                        transfer.expected,
                        &mut transfer.transferred,
                        &transfer.overlapped,
                    )
                }
            } else {
                unsafe {
                    WinUsb_WritePipe(
                        self.interface,
                        pipe,
                        *buffer,
                        transfer.expected,
                        &mut transfer.transferred,
                        &transfer.overlapped,
                    )
                }
            };
            if started == 0 {
                let error = unsafe { GetLastError() };
                if error != ERROR_IO_PENDING {
                    pending.pop();
                    self.cancel_pending(&mut pending);
                    return Err(TransportError::Windows {
                        code: error,
                        context: if mutable {
                            "overlapped bulk read failed"
                        } else {
                            "overlapped bulk write failed"
                        },
                    });
                }
            }
        }
        Ok(pending)
    }

    /// Abort all transfers already submitted for a batch before returning an
    /// error.  WinUSB keeps an overlapped request alive after the caller sees
    /// the submit failure, so dropping the event handles without cancelling
    /// would leave the device endpoint with a dangling request.
    fn cancel_pending(&mut self, pending: &mut [Box<PendingTransfer>]) {
        if pending.is_empty() {
            return;
        }
        let mut aborted = [false; 3];
        for transfer in pending.iter() {
            let slot = Self::raw_io_slot(transfer.pipe);
            if !aborted[slot] {
                unsafe {
                    WinUsb_AbortPipe(self.interface, transfer.pipe);
                }
                aborted[slot] = true;
            }
        }
        for transfer in pending {
            unsafe {
                let _ = WinUsb_GetOverlappedResult(
                    self.interface,
                    &transfer.overlapped,
                    &mut transfer.transferred,
                    1,
                );
            }
        }
    }

    fn complete_transfer(
        &mut self,
        transfer: &mut PendingTransfer,
        mutable: bool,
    ) -> Result<(), TransportError> {
        let pipe = transfer.pipe;
        let mut offset = 0u32;
        loop {
            let completed = unsafe {
                WinUsb_GetOverlappedResult(
                    self.interface,
                    &transfer.overlapped,
                    &mut transfer.transferred,
                    1,
                )
            };
            if completed == 0 {
                return Err(Self::last_error(if mutable {
                    "overlapped bulk read completion failed"
                } else {
                    "overlapped bulk write completion failed"
                }));
            }
            if transfer.transferred == 0 {
                return Err(TransportError::EmptyTransfer);
            }
            offset = offset.saturating_add(transfer.transferred);
            if offset >= transfer.expected {
                return Ok(());
            }

            // WinUSB may complete a bulk request on a short packet.  The
            // stream protocol still requires the full frame, so re-submit
            // the remaining portion instead of treating the short packet as
            // a fatal transport error (the synchronous path already did this
            // implicitly in read_exact/write_all).
            unsafe {
                ResetEvent(transfer.overlapped.hEvent);
            }
            transfer.transferred = 0;
            let remaining = transfer.expected - offset;
            let buffer = unsafe { transfer.buffer.add(offset as usize) };
            let started = if mutable {
                unsafe {
                    WinUsb_ReadPipe(
                        self.interface,
                        pipe,
                        buffer,
                        remaining,
                        &mut transfer.transferred,
                        &transfer.overlapped,
                    )
                }
            } else {
                unsafe {
                    WinUsb_WritePipe(
                        self.interface,
                        pipe,
                        buffer,
                        remaining,
                        &mut transfer.transferred,
                        &transfer.overlapped,
                    )
                }
            };
            if started == 0 {
                let error = unsafe { GetLastError() };
                if error != ERROR_IO_PENDING {
                    return Err(TransportError::Windows {
                        code: error,
                        context: if mutable {
                            "overlapped bulk read retry failed"
                        } else {
                            "overlapped bulk write retry failed"
                        },
                    });
                }
            }
        }
    }

    fn complete_batch(
        &mut self,
        pending: &mut [Box<PendingTransfer>],
        mutable: bool,
    ) -> Result<(), TransportError> {
        let mut first_error = None;
        for transfer in pending {
            if let Err(error) = self.complete_transfer(transfer.as_mut(), mutable) {
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
        }
        if let Some(error) = first_error {
            return Err(error);
        }
        Ok(())
    }
}

impl Drop for WinUsbTransport {
    fn drop(&mut self) {
        self.close();
        for event in &mut self.events {
            if !event.is_null() {
                unsafe {
                    CloseHandle(*event);
                }
                *event = null_mut();
            }
        }
    }
}

impl Transport for WinUsbTransport {
    fn open(&mut self) -> Result<(), TransportError> {
        if self.is_open() {
            return Ok(());
        }
        for guid in &INTERFACE_GUIDS {
            if unsafe { self.try_guid(guid)? } {
                return Ok(());
            }
        }
        Err(TransportError::NotFound)
    }

    fn close(&mut self) {
        unsafe {
            if !self.interface.is_null() {
                WinUsb_Free(self.interface);
            }
            if !self.device.is_null() && self.device != INVALID_HANDLE_VALUE {
                CloseHandle(self.device);
            }
        }
        self.interface = null_mut();
        self.device = null_mut();
        self.raw_io = [false; 3];
        self.stream_out_toggle = 0;
    }

    fn is_open(&self) -> bool {
        !self.interface.is_null()
    }

    fn write_all(&mut self, mut data: &[u8]) -> Result<(), TransportError> {
        if !self.is_open() {
            return Err(TransportError::NotOpen);
        }
        self.apply_raw_io(PIPE_OUT, false);
        // Protocol command frames always use the first OUT endpoint and also
        // re-synchronize the stream toggle so the next upload starts on EP1.
        self.stream_out_toggle = 0;
        while !data.is_empty() {
            let mut written = 0;
            if unsafe {
                WinUsb_WritePipe(
                    self.interface,
                    PIPE_OUT,
                    data.as_ptr() as *mut u8,
                    data.len().min(u32::MAX as usize) as u32,
                    &mut written,
                    null_mut(),
                )
            } == 0
            {
                return Err(Self::last_error("bulk write failed"));
            }
            if written == 0 {
                return Err(TransportError::EmptyTransfer);
            }
            data = &data[written as usize..];
        }
        Ok(())
    }

    fn read_exact(&mut self, mut data: &mut [u8]) -> Result<(), TransportError> {
        if !self.is_open() {
            return Err(TransportError::NotOpen);
        }
        self.apply_raw_io(PIPE_IN, false);
        while !data.is_empty() {
            let mut read = 0;
            if unsafe {
                WinUsb_ReadPipe(
                    self.interface,
                    PIPE_IN,
                    data.as_mut_ptr(),
                    data.len().min(u32::MAX as usize) as u32,
                    &mut read,
                    null_mut(),
                )
            } == 0
            {
                return Err(Self::last_error("bulk read failed"));
            }
            if read == 0 {
                return Err(TransportError::EmptyTransfer);
            }
            let (_, rest) = data.split_at_mut(read as usize);
            data = rest;
        }
        Ok(())
    }

    fn write_batch(&mut self, buffers: &[&[u8]]) -> Result<(), TransportError> {
        if !self.is_open() {
            return Err(TransportError::NotOpen);
        }
        if buffers.is_empty() {
            return Ok(());
        }
        if buffers.len() > MAX_BATCH_TRANSFERS {
            for buffer in buffers {
                // Recurse one chunk at a time so the OUT toggle stays consistent.
                self.write_batch(std::slice::from_ref(buffer))?;
            }
            return Ok(());
        }
        let descriptors: Vec<(*const u8, usize)> = buffers
            .iter()
            .map(|buffer| (buffer.as_ptr(), buffer.len()))
            .collect();
        // Alternate across the two bulk OUT endpoints so the device can keep
        // one armed while the other completes. The toggle persists across
        // batches so a trailing single chunk still lands on the endpoint the
        // firmware armed for it.
        let mut toggle = self.stream_out_toggle;
        let pipes: Vec<u8> = (0..buffers.len())
            .map(|_| {
                let pipe = if toggle == 0 { PIPE_OUT } else { PIPE_OUT2 };
                toggle ^= 1;
                pipe
            })
            .collect();
        let aligned = packet_aligned(&descriptors);
        self.apply_raw_io(PIPE_OUT, aligned);
        self.apply_raw_io(PIPE_OUT2, aligned);
        let mut pending = self.submit_batch(&pipes, &descriptors, false)?;
        let result = self.complete_batch(&mut pending, false);
        if result.is_ok() {
            self.stream_out_toggle = toggle;
        }
        result
    }

    fn read_batch(&mut self, buffers: &mut [&mut [u8]]) -> Result<(), TransportError> {
        if !self.is_open() {
            return Err(TransportError::NotOpen);
        }
        if buffers.len() <= 1 || buffers.len() > MAX_BATCH_TRANSFERS {
            for buffer in buffers {
                self.read_exact(buffer)?;
            }
            return Ok(());
        }
        let descriptors: Vec<(*const u8, usize)> = buffers
            .iter_mut()
            .map(|buffer| (buffer.as_mut_ptr() as *const u8, buffer.len()))
            .collect();
        let pipes = vec![PIPE_IN; buffers.len()];
        self.apply_raw_io(PIPE_IN, packet_aligned(&descriptors));
        let mut pending = self.submit_batch(&pipes, &descriptors, true)?;
        self.complete_batch(&mut pending, true)
    }
}

fn packet_aligned(descriptors: &[(*const u8, usize)]) -> bool {
    descriptors
        .iter()
        .all(|(_, length)| length % BULK_PACKET_SIZE == 0)
}
