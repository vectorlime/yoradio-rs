//! Receives the Wi-Fi networks from `scripts/send_wifi.py` over the cable that carries the log.

use alloc::vec::Vec;
use core::ptr;

use idf_sys::{CONFIG_ESP_CONSOLE_UART_NUM, UsbSerialJtagDriverConfig};
use yoradio_net::wifi::{Inbox, Network};

use crate::error::{Error, check};

const UART: idf_sys::UartPort = CONFIG_ESP_CONSOLE_UART_NUM as idf_sys::UartPort;
/// Holds the longest list of networks while the main loop draws.
const BUFFER: u16 = 2048;
const CHUNK: usize = 256;

/// The log goes to the serial port and to the USB port of the chip; either may be connected.
pub struct Console {
    uart: Inbox,
    usb: Inbox,
}

impl Console {
    /// To be called once.
    pub fn new() -> Result<Self, Error> {
        // SAFETY: the port has no driver yet; without an event queue its pointer may be null.
        check("uart_driver_install", unsafe {
            idf_sys::uart_driver_install(UART, i32::from(BUFFER), 0, 0, ptr::null_mut(), 0)
        })?;
        let mut config = UsbSerialJtagDriverConfig {
            tx_buffer_size: u32::from(BUFFER),
            rx_buffer_size: u32::from(BUFFER),
        };
        // SAFETY: the configuration is only read during the call.
        check("usb_serial_jtag_driver_install", unsafe {
            idf_sys::usb_serial_jtag_driver_install(&mut config)
        })?;
        Ok(Self { uart: Inbox::default(), usb: Inbox::default() })
    }

    /// The networks that have arrived, if any. Does not wait; to be called regularly.
    pub fn networks(&mut self) -> Option<Vec<Network>> {
        let mut chunk = [0u8; CHUNK];
        // SAFETY: the driver is installed and the buffer has the given size.
        let count =
            unsafe { idf_sys::uart_read_bytes(UART, chunk.as_mut_ptr().cast(), CHUNK as u32, 0) };
        let from_uart = receive(&mut self.uart, &chunk, count);
        // SAFETY: as above.
        let count = unsafe {
            idf_sys::usb_serial_jtag_read_bytes(chunk.as_mut_ptr().cast(), CHUNK as u32, 0)
        };
        receive(&mut self.usb, &chunk, count).or(from_uart)
    }
}

/// A negative count is an error of the driver: nothing was read.
fn receive(inbox: &mut Inbox, chunk: &[u8], count: i32) -> Option<Vec<Network>> {
    let count = usize::try_from(count).unwrap_or(0);
    chunk.iter().take(count).filter_map(|&byte| inbox.push(byte)).last()
}
