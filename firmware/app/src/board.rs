//! Wiring of the Guition JC8048F550C_I.

/// Blue 0-4, green 0-5, red 0-4.
pub const LCD_DATA: [i32; 16] = [36, 37, 38, 39, 46, 7, 35, 51, 50, 49, 48, 4, 5, 0, 1, 6];
pub const LCD_DE: i32 = 43;
pub const LCD_HSYNC: i32 = 44;
pub const LCD_VSYNC: i32 = 45;
pub const LCD_PCLK: i32 = 40;
pub const LCD_PCLK_HZ: u32 = 24_000_000;
/// The same on all four sides of the picture, in pixels.
pub const LCD_PORCH: u32 = 8;
pub const LCD_SYNC_WIDTH: u32 = 4;

pub const BACKLIGHT: i32 = 17;
pub const BRIGHTNESS_PERCENT: u32 = 100;

/// Shared by the touch panel and the audio codec.
pub const I2C_SDA: i32 = 2;
pub const I2C_SCL: i32 = 3;
pub const I2C_HZ: u32 = 100_000;

/// ES8389
pub const CODEC_ADDRESS: u8 = 0x10;
pub const I2S_BCLK: i32 = 54;
pub const I2S_WS: i32 = 47;
pub const I2S_DOUT: i32 = 56;
/// High turns it on.
pub const AMPLIFIER: i32 = 42;

/// The slot of the SD card, used over SPI.
pub const CARD_CLK: i32 = 24;
pub const CARD_MOSI: i32 = 25;
pub const CARD_MISO: i32 = 20;
pub const CARD_CS: i32 = 23;
/// Not used over SPI, but they must not float.
pub const CARD_D1: i32 = 21;
pub const CARD_D2: i32 = 22;
/// Low turns it on.
pub const CARD_POWER: i32 = 19;
/// At 20 MHz the card stopped answering once.
pub const CARD_KHZ: i32 = 10_000;
