//! The 800x480 RGB panel.

use core::ptr;

use idf_sys::{EspLcdPanelHandle, EspLcdRgbPanelConfig, LCD_CLK_SRC_DEFAULT, LCD_COLOR_FMT_RGB565};
use yoradio_ui::{
    color::Color,
    geometry::{HEIGHT, Rect, WIDTH},
    painter::Panel,
};

use crate::{
    board,
    error::{Error, check},
};

pub struct Display {
    panel: EspLcdPanelHandle,
}

impl Display {
    pub fn new() -> Result<Self, Error> {
        let mut config = EspLcdRgbPanelConfig {
            clk_src: LCD_CLK_SRC_DEFAULT,
            data_width: board::LCD_DATA.len(),
            in_color_format: LCD_COLOR_FMT_RGB565,
            out_color_format: LCD_COLOR_FMT_RGB565,
            num_fbs: 1,
            dma_burst_size: 64,
            hsync_gpio_num: board::LCD_HSYNC,
            vsync_gpio_num: board::LCD_VSYNC,
            de_gpio_num: board::LCD_DE,
            pclk_gpio_num: board::LCD_PCLK,
            disp_gpio_num: -1,
            ..Default::default()
        };
        config.data_gpio_nums.fill(-1);
        config.data_gpio_nums[..board::LCD_DATA.len()].copy_from_slice(&board::LCD_DATA);
        config.flags.set_fb_in_psram(1);
        let timings = &mut config.timings;
        timings.pclk_hz = board::LCD_PCLK_HZ;
        timings.h_res = WIDTH as u32;
        timings.v_res = HEIGHT as u32;
        timings.hsync_pulse_width = board::LCD_SYNC_WIDTH;
        timings.hsync_back_porch = board::LCD_PORCH;
        timings.hsync_front_porch = board::LCD_PORCH;
        timings.vsync_pulse_width = board::LCD_SYNC_WIDTH;
        timings.vsync_back_porch = board::LCD_PORCH;
        timings.vsync_front_porch = board::LCD_PORCH;
        timings.flags.set_hsync_idle_low(1);
        timings.flags.set_vsync_idle_low(1);
        timings.flags.set_pclk_active_neg(1);

        let mut panel: EspLcdPanelHandle = ptr::null_mut();
        // SAFETY: the configuration is complete and only read during the call.
        check("esp_lcd_new_rgb_panel", unsafe {
            idf_sys::esp_lcd_new_rgb_panel(&config, &mut panel)
        })?;
        // SAFETY: the handle comes from the successful call above, here and below.
        check("esp_lcd_panel_reset", unsafe { idf_sys::esp_lcd_panel_reset(panel) })?;
        // SAFETY: see above.
        check("esp_lcd_panel_init", unsafe { idf_sys::esp_lcd_panel_init(panel) })?;
        // The panel is mounted upside down.
        // SAFETY: see above.
        check("esp_lcd_panel_mirror", unsafe { idf_sys::esp_lcd_panel_mirror(panel, true, true) })?;
        Ok(Self { panel })
    }
}

impl Panel for Display {
    type Error = Error;

    fn show(&mut self, area: Rect, pixels: &[Color]) -> Result<(), Error> {
        assert_eq!(pixels.len(), area.area());
        // SAFETY: the driver copies exactly `area` out of `pixels` before it returns.
        check("esp_lcd_panel_draw_bitmap", unsafe {
            idf_sys::esp_lcd_panel_draw_bitmap(
                self.panel,
                area.x,
                area.y,
                area.right(),
                area.bottom(),
                pixels.as_ptr().cast(),
            )
        })
    }
}
