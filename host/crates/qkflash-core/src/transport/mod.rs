use thiserror::Error;

#[derive(Debug, Error)]
pub enum TransportError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("QKFlash programmer was not found")]
    NotFound,
    #[error("transport is not open")]
    NotOpen,
    #[error("WinUSB error {code}: {context}")]
    Windows { code: u32, context: &'static str },
    #[error("WinUSB transport is only available on Windows")]
    Unsupported,
    #[error("transport returned an empty transfer")]
    EmptyTransfer,
}

pub trait Transport: Send {
    fn open(&mut self) -> Result<(), TransportError>;
    fn close(&mut self);
    fn is_open(&self) -> bool;
    fn write_all(&mut self, data: &[u8]) -> Result<(), TransportError>;
    fn read_exact(&mut self, data: &mut [u8]) -> Result<(), TransportError>;

    /// Submit several independent stream transfers before waiting for them.
    ///
    /// The default implementation preserves the old serialized behavior so
    /// non-Windows transports and test doubles remain simple.  WinUSB
    /// overrides this with overlapped transfers to keep the bulk endpoint
    /// fed while the previous packet is completing.
    fn write_batch(&mut self, buffers: &[&[u8]]) -> Result<(), TransportError> {
        for buffer in buffers {
            self.write_all(buffer)?;
        }
        Ok(())
    }

    fn read_batch(&mut self, buffers: &mut [&mut [u8]]) -> Result<(), TransportError> {
        for buffer in buffers {
            self.read_exact(buffer)?;
        }
        Ok(())
    }
}

impl<T: Transport + ?Sized> Transport for Box<T> {
    fn open(&mut self) -> Result<(), TransportError> {
        (**self).open()
    }
    fn close(&mut self) {
        (**self).close()
    }
    fn is_open(&self) -> bool {
        (**self).is_open()
    }
    fn write_all(&mut self, data: &[u8]) -> Result<(), TransportError> {
        (**self).write_all(data)
    }
    fn read_exact(&mut self, data: &mut [u8]) -> Result<(), TransportError> {
        (**self).read_exact(data)
    }
    fn write_batch(&mut self, buffers: &[&[u8]]) -> Result<(), TransportError> {
        (**self).write_batch(buffers)
    }
    fn read_batch(&mut self, buffers: &mut [&mut [u8]]) -> Result<(), TransportError> {
        (**self).read_batch(buffers)
    }
}

#[cfg(windows)]
mod winusb;

#[cfg(windows)]
mod hotplug;

#[cfg(windows)]
pub use hotplug::{PresenceEvent, spawn_presence_watcher};
#[cfg(windows)]
pub use winusb::programmer_present;

#[cfg(windows)]
pub fn default_transport() -> Box<dyn Transport> {
    Box::new(winusb::WinUsbTransport::new())
}

#[cfg(not(windows))]
pub fn default_transport() -> Box<dyn Transport> {
    Box::new(UnsupportedTransport)
}

#[cfg(not(windows))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresenceEvent {
    Arrived,
    Removed,
}

#[cfg(not(windows))]
pub fn spawn_presence_watcher<F>(_on_event: F)
where
    F: FnMut(PresenceEvent) + Send + 'static,
{
}

#[cfg(not(windows))]
pub fn programmer_present() -> bool {
    false
}

#[cfg(not(windows))]
struct UnsupportedTransport;

#[cfg(not(windows))]
impl Transport for UnsupportedTransport {
    fn open(&mut self) -> Result<(), TransportError> {
        Err(TransportError::Unsupported)
    }
    fn close(&mut self) {}
    fn is_open(&self) -> bool {
        false
    }
    fn write_all(&mut self, _: &[u8]) -> Result<(), TransportError> {
        Err(TransportError::Unsupported)
    }
    fn read_exact(&mut self, _: &mut [u8]) -> Result<(), TransportError> {
        Err(TransportError::Unsupported)
    }
}
