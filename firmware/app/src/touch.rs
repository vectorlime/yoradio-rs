//! The GT911 touch panel. Its reset and interrupt pins are not wired, so it is only polled and
//! keeps the configuration it was delivered with.

use log::{info, warn};
use yoradio_ui::{
    geometry::Point,
    gt911::{self, Mapping, Status},
};

use crate::{
    error::Error,
    i2c::{Bus, Device},
};

pub struct Touch {
    device: Device,
    mapping: Mapping,
    finger: Option<Point>,
    /// The last read failed; keeps the log short.
    failing: bool,
}

impl Touch {
    pub fn new(bus: &Bus) -> Result<Self, Error> {
        for address in gt911::ADDRESSES {
            if !bus.answers(address) {
                continue;
            }
            let device = bus.device(address)?;
            if !device.read::<4>(gt911::REG_PRODUCT_ID)?.starts_with(gt911::PRODUCT_ID) {
                continue;
            }
            let resolution = device.read(gt911::REG_RESOLUTION)?;
            let mapping = Mapping::new(resolution).ok_or(Error::TouchResolution)?;
            info!("GT911 at {address:#04x}, {mapping:?}");
            return Ok(Self { device, mapping, finger: None, failing: false });
        }
        Err(Error::TouchNotFound)
    }

    /// Where the finger is now.
    pub fn finger(&mut self) -> Option<Point> {
        let result = self.poll();
        if let Err(error) = &result
            && !self.failing
        {
            warn!("touch: {error}");
        }
        // The finger must not stay down when the panel has stopped answering.
        if result.is_err() && self.failing {
            self.finger = None;
        }
        self.failing = result.is_err();
        self.finger
    }

    fn poll(&mut self) -> Result<(), Error> {
        let [status] = self.device.read(gt911::REG_STATUS)?;
        match gt911::status(status) {
            Status::NotReady => return Ok(()),
            Status::Garbage => {}
            Status::Released => self.finger = None,
            Status::Touched => {
                let point = self.device.read(gt911::REG_POINT)?;
                self.finger = Some(self.mapping.point(point));
            }
        }
        self.device.write(gt911::REG_STATUS, 0)
    }
}
