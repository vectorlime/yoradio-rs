//! The I2C bus of the board.

use core::ptr;

use idf_sys::{
    I2C_ADDR_BIT_LEN_7, I2C_CLK_SRC_DEFAULT, I2cDeviceConfig, I2cMasterBusConfig,
    I2cMasterBusHandle, I2cMasterDevHandle,
};

use crate::{
    board,
    error::{Error, check},
};

const TIMEOUT_MS: i32 = 50;

/// Lives as long as the firmware: nothing ever closes the bus or its devices.
pub struct Bus {
    handle: I2cMasterBusHandle,
}

impl Bus {
    pub fn new() -> Result<Self, Error> {
        let mut config = I2cMasterBusConfig {
            i2c_port: -1,
            sda_io_num: board::I2C_SDA,
            scl_io_num: board::I2C_SCL,
            glitch_ignore_cnt: 7,
            ..Default::default()
        };
        config.__bindgen_anon_1.clk_source = I2C_CLK_SRC_DEFAULT;
        config.flags.set_enable_internal_pullup(1);
        let mut handle: I2cMasterBusHandle = ptr::null_mut();
        // SAFETY: the configuration is complete and only read during the call.
        check("i2c_new_master_bus", unsafe { idf_sys::i2c_new_master_bus(&config, &mut handle) })?;
        Ok(Self { handle })
    }

    /// Whether anything answers at the 7 bit address.
    pub fn answers(&self, address: u8) -> bool {
        // SAFETY: the bus is open.
        let code =
            unsafe { idf_sys::i2c_master_probe(self.handle, u16::from(address), TIMEOUT_MS) };
        code == idf_sys::ESP_OK
    }

    pub fn device(&self, address: u8) -> Result<Device, Error> {
        let config = I2cDeviceConfig {
            dev_addr_length: I2C_ADDR_BIT_LEN_7,
            device_address: u16::from(address),
            scl_speed_hz: board::I2C_HZ,
            ..Default::default()
        };
        let mut handle: I2cMasterDevHandle = ptr::null_mut();
        // SAFETY: the bus is open, the configuration is only read during the call.
        check("i2c_master_bus_add_device", unsafe {
            idf_sys::i2c_master_bus_add_device(self.handle, &config, &mut handle)
        })?;
        Ok(Device { handle })
    }
}

/// A device with register addresses of 8 bits (`_byte`) or 16 bits.
pub struct Device {
    handle: I2cMasterDevHandle,
}

impl Device {
    pub fn read<const N: usize>(&self, register: u16) -> Result<[u8; N], Error> {
        self.request(&register.to_be_bytes())
    }

    pub fn write(&self, register: u16, value: u8) -> Result<(), Error> {
        let [high, low] = register.to_be_bytes();
        self.send(&[high, low, value])
    }

    pub fn read_byte(&self, register: u8) -> Result<u8, Error> {
        let [value] = self.request(&[register])?;
        Ok(value)
    }

    pub fn write_byte(&self, register: u8, value: u8) -> Result<(), Error> {
        self.send(&[register, value])
    }

    fn request<const N: usize>(&self, address: &[u8]) -> Result<[u8; N], Error> {
        let mut data = [0; N];
        // SAFETY: the device is open, both buffers have the given lengths.
        check("i2c_master_transmit_receive", unsafe {
            idf_sys::i2c_master_transmit_receive(
                self.handle,
                address.as_ptr(),
                address.len(),
                data.as_mut_ptr(),
                N,
                TIMEOUT_MS,
            )
        })?;
        Ok(data)
    }

    fn send(&self, data: &[u8]) -> Result<(), Error> {
        // SAFETY: as above.
        check("i2c_master_transmit", unsafe {
            idf_sys::i2c_master_transmit(self.handle, data.as_ptr(), data.len(), TIMEOUT_MS)
        })
    }
}
