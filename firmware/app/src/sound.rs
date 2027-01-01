//! The way of the samples to the loudspeaker: I2S, codec and amplifier.

use core::ptr;

use idf_sys::{
    GPIO_MODE_OUTPUT, GpioConfig, I2S_CLK_SRC_DEFAULT, I2S_DATA_BIT_WIDTH_32BIT,
    I2S_MCLK_MULTIPLE_256, I2S_ROLE_MASTER, I2S_SLOT_BIT_WIDTH_AUTO, I2S_SLOT_MODE_STEREO,
    I2S_STD_SLOT_BOTH, I2sChanConfig, I2sChanHandle, I2sStdConfig,
};
use yoradio_player::RATE;

use crate::{
    board,
    error::{Error, check},
    es8389,
    i2c::Bus,
    task,
};

/// The codec needs the clock of I2S this long before it can be set up.
const CLOCK_MS: u32 = 300;
/// Six buffers of 10 ms.
const BUFFERS: u32 = 6;
const BUFFER_FRAMES: u32 = RATE / 100;
/// Much longer than the buffers last.
const TIMEOUT_MS: u32 = 1000;
const UNUSED: i32 = -1;

pub struct Sound {
    channel: I2sChanHandle,
}

// SAFETY: the driver may be used from any task; `Sound` is the only owner of the channel.
unsafe impl Send for Sound {}

impl Sound {
    /// Plays silence until the first `write`.
    pub fn new(bus: &Bus) -> Result<Self, Error> {
        // Off until the codec is ready, or it pops.
        let config = GpioConfig {
            pin_bit_mask: 1 << board::AMPLIFIER,
            mode: GPIO_MODE_OUTPUT,
            ..Default::default()
        };
        amplifier(false)?;
        // SAFETY: the configuration is complete and only read during the call.
        check("gpio_config", unsafe { idf_sys::gpio_config(&config) })?;
        let channel = open()?;
        task::sleep_ms(CLOCK_MS);
        es8389::start(bus)?;
        amplifier(true)?;
        Ok(Self { channel })
    }

    /// Stereo samples at `RATE`; waits until they fit into the buffers.
    pub fn write(&mut self, samples: &[i32]) -> Result<(), Error> {
        let mut written = 0;
        // SAFETY: the channel runs, the driver copies the samples during the call.
        check("i2s_channel_write", unsafe {
            idf_sys::i2s_channel_write(
                self.channel,
                samples.as_ptr().cast(),
                size_of_val(samples),
                &mut written,
                TIMEOUT_MS,
            )
        })
    }
}

/// Off while a Bluetooth speaker has the sound.
pub fn amplifier(on: bool) -> Result<(), Error> {
    // SAFETY: the pin belongs to the amplifier.
    check("gpio_set_level", unsafe { idf_sys::gpio_set_level(board::AMPLIFIER, u32::from(on)) })
}

fn open() -> Result<I2sChanHandle, Error> {
    let mut config = I2sChanConfig {
        id: 0,
        role: I2S_ROLE_MASTER,
        dma_desc_num: BUFFERS,
        dma_frame_num: BUFFER_FRAMES,
        ..Default::default()
    };
    // Silence instead of the last sound when no samples come.
    config.__bindgen_anon_1.auto_clear = true;
    let mut channel: I2sChanHandle = ptr::null_mut();
    // SAFETY: the configuration is complete and only read during the call.
    check("i2s_new_channel", unsafe {
        idf_sys::i2s_new_channel(&config, &mut channel, ptr::null_mut())
    })?;

    let mut config = I2sStdConfig::default();
    config.clk_cfg.sample_rate_hz = RATE;
    config.clk_cfg.clk_src = I2S_CLK_SRC_DEFAULT;
    config.clk_cfg.mclk_multiple = I2S_MCLK_MULTIPLE_256;
    // The format of Philips, 32 bits for each side.
    config.slot_cfg.data_bit_width = I2S_DATA_BIT_WIDTH_32BIT;
    config.slot_cfg.slot_bit_width = I2S_SLOT_BIT_WIDTH_AUTO;
    config.slot_cfg.slot_mode = I2S_SLOT_MODE_STEREO;
    config.slot_cfg.slot_mask = I2S_STD_SLOT_BOTH;
    config.slot_cfg.ws_width = 32;
    config.slot_cfg.bit_shift = true;
    config.slot_cfg.left_align = true;
    config.gpio_cfg.mclk = UNUSED;
    config.gpio_cfg.bclk = board::I2S_BCLK;
    config.gpio_cfg.ws = board::I2S_WS;
    config.gpio_cfg.dout = board::I2S_DOUT;
    config.gpio_cfg.din = UNUSED;
    // SAFETY: the channel is new, the configuration is copied during the call.
    check("i2s_channel_init_std_mode", unsafe {
        idf_sys::i2s_channel_init_std_mode(channel, &config)
    })?;
    // SAFETY: the channel is configured.
    check("i2s_channel_enable", unsafe { idf_sys::i2s_channel_enable(channel) })?;
    Ok(channel)
}
