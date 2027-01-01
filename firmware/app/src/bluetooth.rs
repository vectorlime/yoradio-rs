//! Sends the sound to a Bluetooth speaker. What to do next is decided by `Link`; here are the calls of
//! ESP-IDF and the packets. Bluetooth starts when it is needed for the first time and then stays on.

use alloc::{boxed::Box, string::String};
use core::{
    ffi::CStr,
    ptr, slice,
    sync::atomic::{AtomicPtr, Ordering},
};

use idf_sys::{
    ESP_A2D_AUDIO_CFG_EVT, ESP_A2D_AUDIO_STATE_EVT, ESP_A2D_AUDIO_STATE_STARTED,
    ESP_A2D_AUDIO_STATE_SUSPEND, ESP_A2D_CONNECTION_STATE_CONNECTED,
    ESP_A2D_CONNECTION_STATE_DISCONNECTED, ESP_A2D_CONNECTION_STATE_EVT, ESP_A2D_MCT_SBC,
    ESP_A2D_MEDIA_CTRL_ACK_EVT, ESP_A2D_MEDIA_CTRL_ACK_SUCCESS, ESP_A2D_MEDIA_CTRL_START,
    ESP_A2D_MEDIA_CTRL_SUSPEND, ESP_A2D_SBC_CIE_ALLOC_MTHD_LOUDNESS, ESP_A2D_SBC_CIE_BLOCK_LEN_4,
    ESP_A2D_SBC_CIE_BLOCK_LEN_8, ESP_A2D_SBC_CIE_BLOCK_LEN_12, ESP_A2D_SBC_CIE_BLOCK_LEN_16,
    ESP_A2D_SBC_CIE_CH_MODE_JOINT_STEREO, ESP_A2D_SBC_CIE_CH_MODE_MONO,
    ESP_A2D_SBC_CIE_NUM_SUBBANDS_8, ESP_A2D_SBC_CIE_SF_48K, ESP_A2D_SEP_REG_STATE_EVT,
    ESP_A2D_SEP_REG_SUCCESS, ESP_BT_CONNECTABLE, ESP_BT_EIR_TYPE_CMPL_LOCAL_NAME,
    ESP_BT_EIR_TYPE_SHORT_LOCAL_NAME, ESP_BT_GAP_CFM_REQ_EVT, ESP_BT_GAP_DEV_PROP_BDNAME,
    ESP_BT_GAP_DEV_PROP_COD, ESP_BT_GAP_DEV_PROP_EIR, ESP_BT_GAP_DISC_RES_EVT,
    ESP_BT_GAP_DISC_STATE_CHANGED_EVT, ESP_BT_GAP_DISCOVERY_STOPPED,
    ESP_BT_INQ_MODE_GENERAL_INQUIRY, ESP_BT_IO_CAP_NONE, ESP_BT_NON_CONNECTABLE,
    ESP_BT_NON_DISCOVERABLE, ESP_BT_PIN_TYPE_FIXED, ESP_BT_SP_IOCAP_MODE, ESP_ERR_INVALID_STATE,
    ESP_OK, EspA2dCbEvent, EspA2dCbParam, EspA2dMcc, EspA2dMediaCtrl, EspBtGapCbEvent,
    EspBtGapCbParam, EspBtGapDevProp,
};
use log::{info, warn};
use yoradio_bluetooth::{Address, BITPOOL, Event, Link, Output, Packer, Speaker, Step, Stream};
use yoradio_memory::OutOfMemory;
use yoradio_player::RATE;
use yoradio_ui::bluetooth::{self, Status};

use crate::{
    error::{Error, check},
    queue::Queue,
    settings::{self, Settings},
    task,
};

const NAME: &CStr = c"yoRadio";
/// What old speakers without a display expect.
const PIN: [u8; 4] = *b"0000";
const EVENTS: u32 = 32;
/// How long the task of Bluetooth waits for room in the queue.
const PATIENCE_MS: u32 = 100;
/// In units of 1.28 s.
const SEARCH: u8 = 10;
/// Parts of the class of a device.
const RENDERING: u32 = 1 << 18;
const MAJOR_MASK: u32 = 0x1F00;
const AUDIO_VIDEO: u32 = 0x0400;

/// So many samples reach the speaker ahead of time, for the moments when Wi-Fi has the antenna.
const AHEAD_MS: u64 = 100;
/// What is later than this is not caught up with.
const LATE_MS: u64 = 200;
const RETRY_MS: u32 = 5;
const RETRIES: u32 = 20;

/// For the callbacks, which get no data of the user.
static QUEUE: AtomicPtr<Queue<Event>> = AtomicPtr::new(ptr::null_mut());

enum Stack {
    Off,
    On(&'static Queue<Event>),
    Failed,
}

pub struct Bluetooth {
    link: Link,
    stack: Stack,
    /// The display shows something else.
    changed: bool,
}

impl Bluetooth {
    /// `speaker` is the one of the last run.
    pub const fn new(speaker: Option<Speaker>) -> Self {
        Self { link: Link::new(speaker), stack: Stack::Off, changed: true }
    }

    pub fn choose(&mut self, index: usize, now: u64) {
        self.link.choose(index, now);
        self.changed = true;
    }

    pub fn forget(&mut self) {
        self.link.forget();
        self.changed = true;
    }

    pub fn output(&self) -> Output {
        self.link.output()
    }

    /// Looks after the connection; returns what the display shows when that has changed. `wanted`
    /// says that the user looks for a speaker.
    pub fn update(
        &mut self,
        wanted: bool,
        playing: bool,
        settings: &Settings,
        now: u64,
    ) -> Option<bluetooth::Bluetooth> {
        if matches!(self.stack, Stack::Off) && (wanted || self.link.speaker().is_some()) {
            self.stack = match start(self.link.speaker().is_some()) {
                Ok(events) => Stack::On(events),
                Err(error) => {
                    warn!("no Bluetooth: {error}");
                    Stack::Failed
                }
            };
            self.changed = true;
        }
        if let Stack::On(events) = self.stack {
            while let Some(event) = events.receive(0) {
                info!("Bluetooth: {event:02x?}");
                self.link.take(event, now);
                self.changed = true;
            }
            while let Some(step) = self.link.step(wanted, playing, now) {
                info!("Bluetooth: {step:02x?}");
                self.carry_out(step, settings, now);
                self.changed = true;
            }
        }
        core::mem::take(&mut self.changed).then(|| match self.stack {
            Stack::On(_) => self.link.view(),
            Stack::Off | Stack::Failed => {
                bluetooth::Bluetooth { status: Status::Unavailable, ..self.link.view() }
            }
        })
    }

    fn carry_out(&mut self, step: Step, settings: &Settings, now: u64) {
        if let Err(error) = self.call(step, settings) {
            warn!("Bluetooth: {error}");
            // Nothing else would report the end of these.
            match step {
                Step::Connect(address) => self.link.take(Event::Disconnected(address), now),
                Step::Search => self.link.take(Event::SearchOver, now),
                Step::Start => self.link.take(Event::NotStarted, now),
                _ => {}
            }
        }
    }

    fn call(&self, step: Step, settings: &Settings) -> Result<(), Error> {
        match step {
            // SAFETY: the stack is on, here and below.
            Step::Search => check("esp_bt_gap_start_discovery", unsafe {
                idf_sys::esp_bt_gap_start_discovery(ESP_BT_INQ_MODE_GENERAL_INQUIRY, SEARCH, 0)
            }),
            // SAFETY: see above.
            Step::EndSearch => check("esp_bt_gap_cancel_discovery", unsafe {
                idf_sys::esp_bt_gap_cancel_discovery()
            }),
            // SAFETY: see above; the address is copied during the call, here and below.
            Step::Connect(mut address) => check("esp_a2d_source_connect", unsafe {
                idf_sys::esp_a2d_source_connect(address.as_mut_ptr())
            }),
            // SAFETY: see above.
            Step::Disconnect(mut address) => check("esp_a2d_source_disconnect", unsafe {
                idf_sys::esp_a2d_source_disconnect(address.as_mut_ptr())
            }),
            // SAFETY: see above.
            Step::Forget(mut address) => check("esp_bt_gap_remove_bond_device", unsafe {
                idf_sys::esp_bt_gap_remove_bond_device(address.as_mut_ptr())
            }),
            Step::Start => control(ESP_A2D_MEDIA_CTRL_START),
            Step::Stop => control(ESP_A2D_MEDIA_CTRL_SUSPEND),
            Step::Save => {
                let speaker = self.link.speaker();
                settings.save_speaker(speaker)?;
                admit(speaker.is_some())
            }
        }
    }
}

fn control(what: EspA2dMediaCtrl) -> Result<(), Error> {
    // SAFETY: the stack is on.
    check("esp_a2d_media_ctrl", unsafe { idf_sys::esp_a2d_media_ctrl(what) })
}

/// Whether speakers may call by themselves. Only for a known one; nobody ever finds the radio.
fn admit(open: bool) -> Result<(), Error> {
    let connectable = if open { ESP_BT_CONNECTABLE } else { ESP_BT_NON_CONNECTABLE };
    // SAFETY: the stack is on.
    check("esp_bt_gap_set_scan_mode", unsafe {
        idf_sys::esp_bt_gap_set_scan_mode(connectable, ESP_BT_NON_DISCOVERABLE)
    })
}

/// Called once; `known` says that there is a speaker to wait for. `Event::Ready` follows when the radio can connect.
fn start(known: bool) -> Result<&'static Queue<Event>, Error> {
    // The tasks of Bluetooth never end, so the queue must not either.
    let events: &'static Queue<Event> = Box::leak(Box::new(Queue::new(EVENTS)?));
    QUEUE.store(ptr::from_ref(events).cast_mut(), Ordering::Release);

    // The keys of the speakers stay with the other settings.
    // SAFETY: called before the stack starts, the name is constant.
    check("esp_bt_config_file_path_update", unsafe {
        idf_sys::esp_bt_config_file_path_update(settings::NAMESPACE.as_ptr())
    })?;
    // SAFETY: the settings partition is open; called once, from the main task.
    check("yoradio_bluetooth_init", unsafe { idf_sys::yoradio_bluetooth_init() })?;
    // SAFETY: the stack is initialized.
    check("esp_bluedroid_enable", unsafe { idf_sys::esp_bluedroid_enable() })?;
    // SAFETY: the stack is on, here and below; the callback lives as long as the firmware.
    check("esp_bt_gap_register_callback", unsafe {
        idf_sys::esp_bt_gap_register_callback(Some(on_gap))
    })?;
    // SAFETY: see above, the name is constant.
    check("esp_bt_gap_set_device_name", unsafe {
        idf_sys::esp_bt_gap_set_device_name(NAME.as_ptr())
    })?;
    // No questions while pairing: speakers cannot answer them.
    let mut abilities = ESP_BT_IO_CAP_NONE as u8;
    // SAFETY: see above, the value is one byte long and copied during the call.
    check("esp_bt_gap_set_security_param", unsafe {
        idf_sys::esp_bt_gap_set_security_param(
            ESP_BT_SP_IOCAP_MODE,
            ptr::from_mut(&mut abilities).cast(),
            1,
        )
    })?;
    let mut pin = [0; 16];
    pin[..PIN.len()].copy_from_slice(&PIN);
    // SAFETY: see above, the digits are copied during the call.
    check("esp_bt_gap_set_pin", unsafe {
        idf_sys::esp_bt_gap_set_pin(ESP_BT_PIN_TYPE_FIXED, PIN.len() as u8, pin.as_mut_ptr())
    })?;
    // SAFETY: see above.
    check("esp_a2d_register_callback", unsafe {
        idf_sys::esp_a2d_register_callback(Some(on_sound))
    })?;
    // SAFETY: see above.
    check("esp_a2d_source_init", unsafe { idf_sys::esp_a2d_source_init() })?;
    let encoding = offer();
    // SAFETY: see above, the encoding is copied during the call.
    check("esp_a2d_source_register_stream_endpoint", unsafe {
        idf_sys::esp_a2d_source_register_stream_endpoint(0, &encoding)
    })?;
    admit(known)?;
    Ok(events)
}

/// The encodings to choose from. `Packer` knows one of them; the specification wants mono and the
/// other lengths in the list, but the radio is the one that chooses.
fn offer() -> EspA2dMcc {
    let mut encoding = EspA2dMcc { type_: ESP_A2D_MCT_SBC as u8, ..Default::default() };
    // SAFETY: all bytes of the union are zero, which is valid for SBC.
    let sbc = unsafe { &mut encoding.cie.sbc_info };
    sbc.set_samp_freq(ESP_A2D_SBC_CIE_SF_48K as u8);
    sbc.set_ch_mode((ESP_A2D_SBC_CIE_CH_MODE_MONO | ESP_A2D_SBC_CIE_CH_MODE_JOINT_STEREO) as u8);
    sbc.set_block_len(
        (ESP_A2D_SBC_CIE_BLOCK_LEN_4
            | ESP_A2D_SBC_CIE_BLOCK_LEN_8
            | ESP_A2D_SBC_CIE_BLOCK_LEN_12
            | ESP_A2D_SBC_CIE_BLOCK_LEN_16) as u8,
    );
    sbc.set_num_subbands(ESP_A2D_SBC_CIE_NUM_SUBBANDS_8 as u8);
    sbc.set_alloc_mthd(ESP_A2D_SBC_CIE_ALLOC_MTHD_LOUDNESS as u8);
    sbc.min_bitpool = 2;
    sbc.max_bitpool = BITPOOL;
    encoding
}

/// The bitpool when `Packer` knows the encoding.
fn bitpool(encoding: &EspA2dMcc) -> Option<u8> {
    if i32::from(encoding.type_) != ESP_A2D_MCT_SBC {
        return None;
    }
    // SAFETY: the type says that this is SBC.
    let sbc = unsafe { &encoding.cie.sbc_info };
    let chosen =
        [sbc.samp_freq(), sbc.ch_mode(), sbc.block_len(), sbc.num_subbands(), sbc.alloc_mthd()];
    let known = [
        ESP_A2D_SBC_CIE_SF_48K,
        ESP_A2D_SBC_CIE_CH_MODE_JOINT_STEREO,
        ESP_A2D_SBC_CIE_BLOCK_LEN_16,
        ESP_A2D_SBC_CIE_NUM_SUBBANDS_8,
        ESP_A2D_SBC_CIE_ALLOC_MTHD_LOUDNESS,
    ];
    (chosen.map(i32::from) == known && (2..=BITPOOL).contains(&sbc.max_bitpool))
        .then_some(sbc.max_bitpool)
}

fn report(event: Event) {
    // SAFETY: the pointer is null or comes from a queue that is never freed.
    let Some(events) = (unsafe { QUEUE.load(Ordering::Acquire).as_ref() }) else { return };
    if let Err(event) = events.send(event, PATIENCE_MS) {
        warn!("Bluetooth: {event:02x?} is lost");
    }
}

/// Runs in the task of Bluetooth.
unsafe extern "C" fn on_sound(event: EspA2dCbEvent, param: *mut EspA2dCbParam) {
    // SAFETY: valid during the call; the event tells which part of the union is set.
    let param = unsafe { &*param };
    let event = match event {
        ESP_A2D_SEP_REG_STATE_EVT => {
            // SAFETY: see above, here and below.
            let state = unsafe { param.a2d_sep_reg_stat }.reg_state;
            if state != ESP_A2D_SEP_REG_SUCCESS {
                warn!("Bluetooth: the encoding was not accepted: {state}");
                return;
            }
            Event::Ready
        }
        ESP_A2D_AUDIO_CFG_EVT => {
            // SAFETY: see above.
            Event::Encoding(bitpool(unsafe { &param.audio_cfg.mcc }))
        }
        ESP_A2D_CONNECTION_STATE_EVT => {
            // SAFETY: see above.
            let connection = unsafe { param.conn_stat };
            let address = connection.remote_bda;
            match connection.state {
                ESP_A2D_CONNECTION_STATE_CONNECTED => Event::Connected {
                    address,
                    handle: connection.conn_hdl,
                    bytes: connection.audio_mtu,
                },
                ESP_A2D_CONNECTION_STATE_DISCONNECTED => Event::Disconnected(address),
                _ => return,
            }
        }
        ESP_A2D_MEDIA_CTRL_ACK_EVT => {
            // SAFETY: see above.
            let answer = unsafe { param.media_ctrl_stat };
            let done = answer.status == ESP_A2D_MEDIA_CTRL_ACK_SUCCESS;
            match answer.cmd {
                ESP_A2D_MEDIA_CTRL_START if done => Event::Started,
                ESP_A2D_MEDIA_CTRL_START => Event::NotStarted,
                ESP_A2D_MEDIA_CTRL_SUSPEND if done => Event::Stopped,
                _ => return,
            }
        }
        ESP_A2D_AUDIO_STATE_EVT => {
            // SAFETY: see above.
            match unsafe { param.audio_stat }.state {
                ESP_A2D_AUDIO_STATE_STARTED => Event::Started,
                ESP_A2D_AUDIO_STATE_SUSPEND => Event::Stopped,
                _ => return,
            }
        }
        _ => return,
    };
    report(event);
}

/// Runs in the task of Bluetooth.
unsafe extern "C" fn on_gap(event: EspBtGapCbEvent, param: *mut EspBtGapCbParam) {
    // SAFETY: valid during the call; the event tells which part of the union is set.
    let param = unsafe { &mut *param };
    match event {
        ESP_BT_GAP_DISC_RES_EVT => {
            // SAFETY: see above, here and below.
            let found = unsafe { param.disc_res };
            let count = usize::try_from(found.num_prop).unwrap_or(0);
            if count == 0 || found.prop.is_null() {
                return;
            }
            // SAFETY: the list has this length and is valid during the call.
            let properties = unsafe { slice::from_raw_parts(found.prop, count) };
            if properties.iter().any(is_speaker) {
                report(Event::Found(found.bda, properties.iter().find_map(name)));
            }
        }
        ESP_BT_GAP_DISC_STATE_CHANGED_EVT => {
            // SAFETY: see above.
            if unsafe { param.disc_st_chg }.state == ESP_BT_GAP_DISCOVERY_STOPPED {
                report(Event::SearchOver);
            }
        }
        ESP_BT_GAP_CFM_REQ_EVT => {
            // SAFETY: see above.
            let address: &mut Address = unsafe { &mut param.cfm_req.bda };
            // SAFETY: the stack is on, the address is copied during the call.
            let code = unsafe { idf_sys::esp_bt_gap_ssp_confirm_reply(address.as_mut_ptr(), true) };
            if let Err(error) = check("esp_bt_gap_ssp_confirm_reply", code) {
                warn!("Bluetooth: {error}");
            }
        }
        _ => {}
    }
}

fn is_speaker(property: &EspBtGapDevProp) -> bool {
    if property.type_ != ESP_BT_GAP_DEV_PROP_COD || property.val.is_null() {
        return false;
    }
    // SAFETY: this property is a number of 32 bits, not always aligned.
    let class = unsafe { property.val.cast::<u32>().read_unaligned() };
    class & RENDERING != 0 || class & MAJOR_MASK == AUDIO_VIDEO
}

fn name(property: &EspBtGapDevProp) -> Option<String> {
    let value = property.val.cast::<u8>().cast_const();
    if value.is_null() {
        return None;
    }
    let (start, length) = match property.type_ {
        ESP_BT_GAP_DEV_PROP_BDNAME => (value, usize::try_from(property.len).ok()?),
        ESP_BT_GAP_DEV_PROP_EIR => {
            [ESP_BT_EIR_TYPE_CMPL_LOCAL_NAME, ESP_BT_EIR_TYPE_SHORT_LOCAL_NAME].iter().find_map(
                |&kind| {
                    let mut length = 0;
                    // SAFETY: the property is the whole answer of the device, which is only read.
                    let start = unsafe {
                        idf_sys::esp_bt_gap_resolve_eir_data(
                            value.cast_mut(),
                            kind as u8,
                            &mut length,
                        )
                    };
                    (!start.is_null()).then_some((start.cast_const(), usize::from(length)))
                },
            )?
        }
        _ => return None,
    };
    // SAFETY: the name has this length and is valid during the call.
    let name = unsafe { slice::from_raw_parts(start, length) };
    let name = yoradio_memory::lossy(name).ok()?;
    let name = name.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    (!name.is_empty()).then(|| name.into())
}

/// Sends the sound to the speaker at the speed of the clock.
pub struct Wireless {
    stream: Stream,
    packer: Packer,
    /// When the first sample was due, and how many were sent since.
    start: u64,
    samples: u64,
}

impl Wireless {
    pub fn new(stream: Stream) -> Result<Self, OutOfMemory> {
        let packer = Packer::new(stream.bitpool, stream.bytes)?;
        Ok(Self { stream, packer, start: task::now_ms(), samples: 0 })
    }

    /// Stereo samples at `RATE`; waits until it is time for them.
    pub fn write(&mut self, mut samples: &[i32]) -> Result<(), Error> {
        while let Some((packet, frames)) = self.packer.next(&mut samples) {
            let now = task::now_ms();
            let due = self.start + self.samples * 1000 / u64::from(RATE);
            if now > due + LATE_MS {
                (self.start, self.samples) = (now, 0);
            } else if let Some(wait) = due.checked_sub(now + AHEAD_MS) {
                task::sleep_ms(u32::try_from(wait).unwrap_or(0));
            }
            // The counter of the packets goes round.
            let timestamp = self.samples as u32;
            self.samples += u64::from(frames) * u64::from(Packer::FRAME);
            send(self.stream.handle, packet, frames, timestamp)?;
        }
        Ok(())
    }
}

fn send(handle: u16, packet: &[u8], frames: u16, timestamp: u32) -> Result<(), Error> {
    let length = u16::try_from(packet.len()).map_err(|_| Error::OutOfMemory)?;
    // SAFETY: may be called from any task; null when there is no memory.
    let buffer = unsafe { idf_sys::esp_a2d_audio_buff_alloc(length) };
    if buffer.is_null() {
        return Err(Error::OutOfMemory);
    }
    // SAFETY: the buffer is new and has room for `length` bytes.
    unsafe {
        ptr::copy_nonoverlapping(packet.as_ptr(), (*buffer).data, packet.len());
        (*buffer).data_len = length;
        (*buffer).number_frame = frames;
        (*buffer).timestamp = timestamp;
    }
    let mut code = ESP_ERR_INVALID_STATE;
    for _ in 0..RETRIES {
        // SAFETY: the buffer is complete; the stack takes it over only when it returns `ESP_OK`.
        code = unsafe { idf_sys::esp_a2d_source_audio_data_send(handle, buffer) };
        // Otherwise the queue of the stack is full.
        if code == ESP_OK || code == ESP_ERR_INVALID_STATE {
            break;
        }
        task::sleep_ms(RETRY_MS);
    }
    if code != ESP_OK {
        // SAFETY: the buffer still belongs to this function.
        unsafe { idf_sys::esp_a2d_audio_buff_free(buffer) };
    }
    check("esp_a2d_source_audio_data_send", code)
}
