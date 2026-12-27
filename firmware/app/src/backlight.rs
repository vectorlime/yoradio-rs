//! Brightness of the display.

use idf_sys::{
    LEDC_AUTO_CLK, LEDC_CHANNEL_0, LEDC_LOW_SPEED_MODE, LEDC_TIMER_0, LEDC_TIMER_10_BIT,
    LedcChannelConfig, LedcTimerConfig,
};

use crate::{
    board,
    error::{Error, check},
};

const MAX_DUTY: u32 = 1 << 10;
const PWM_HZ: u32 = 5000;

pub struct Backlight;

impl Backlight {
    /// Starts dark: the display shows garbage until the first picture is there.
    pub fn new() -> Result<Self, Error> {
        let timer = LedcTimerConfig {
            speed_mode: LEDC_LOW_SPEED_MODE,
            duty_resolution: LEDC_TIMER_10_BIT,
            timer_num: LEDC_TIMER_0,
            freq_hz: PWM_HZ,
            clk_cfg: LEDC_AUTO_CLK,
            ..Default::default()
        };
        // SAFETY: the structure is complete and only read during the call.
        check("ledc_timer_config", unsafe { idf_sys::ledc_timer_config(&timer) })?;
        let channel = LedcChannelConfig {
            gpio_num: board::BACKLIGHT,
            speed_mode: LEDC_LOW_SPEED_MODE,
            channel: LEDC_CHANNEL_0,
            timer_sel: LEDC_TIMER_0,
            ..Default::default()
        };
        // SAFETY: as above.
        check("ledc_channel_config", unsafe { idf_sys::ledc_channel_config(&channel) })?;
        Ok(Self)
    }

    pub fn set(&self, percent: u32) -> Result<(), Error> {
        let duty = percent.min(100) * MAX_DUTY / 100;
        // SAFETY: `new` has configured the channel.
        check("ledc_set_duty", unsafe {
            idf_sys::ledc_set_duty(LEDC_LOW_SPEED_MODE, LEDC_CHANNEL_0, duty)
        })?;
        // SAFETY: as above.
        check("ledc_update_duty", unsafe {
            idf_sys::ledc_update_duty(LEDC_LOW_SPEED_MODE, LEDC_CHANNEL_0)
        })
    }
}
