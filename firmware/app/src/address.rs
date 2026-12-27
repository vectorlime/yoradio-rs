//! Finds the address of a server by its name. ESP-IDF would do that by itself, but nobody could
//! interrupt it.

use alloc::boxed::Box;
use core::{
    cell::UnsafeCell,
    ffi::{CStr, c_char, c_void},
    ptr,
    sync::atomic::{AtomicU32, Ordering},
};

use idf_sys::{ERR_INPROGRESS, ERR_OK, ERR_VAL, IpAddr};
use yoradio_memory::boxed;

use crate::{connection::Failure, task};

/// The network asks up to three servers several times each and gives up by itself.
const TIMEOUT_MS: u64 = 30_000;
/// Time between two looks at whether the answer is there.
const SLICE_MS: u32 = 10;
/// More than the longest address has, with the zero at its end.
const MAX_TEXT: usize = 64;

/// The states of a search. When both sides are through with it, the second one frees it.
const WAITING: u32 = 0;
const ANSWERED: u32 = 1;
const GIVEN_UP: u32 = 2;

struct Search {
    state: AtomicU32,
    /// Belongs to the task of the network until the state is `ANSWERED`.
    address: UnsafeCell<Option<IpAddr>>,
}

type Shared = *mut [Search; 1];

/// What the task of the network is told.
struct Order<'a> {
    name: &'a CStr,
    search: Shared,
    /// The answer, when it is known already.
    address: IpAddr,
    code: i32,
}

/// An address as text.
pub struct Address([c_char; MAX_TEXT]);

impl Address {
    /// Ends early once `wanted` returns false.
    pub fn find(name: &CStr, wanted: impl Fn() -> bool) -> Result<Self, Failure> {
        let search = Search { state: AtomicU32::new(WAITING), address: UnsafeCell::new(None) };
        let search: Shared = Box::into_raw(boxed(search)?);
        let mut order = Order { name, search, address: IpAddr::default(), code: ERR_VAL };
        // SAFETY: waits until `ask` has returned, so the order lives long enough.
        unsafe { idf_sys::esp_netif_tcpip_exec(Some(ask), ptr::from_mut(&mut order).cast()) };
        if order.code == ERR_INPROGRESS {
            return Self::from(&wait(search, wanted)?);
        }
        // SAFETY: made from a box above, and nobody will call `answer`.
        drop(unsafe { Box::from_raw(search) });
        if order.code == ERR_OK { Self::from(&order.address) } else { Err(Failure::Connect) }
    }

    fn from(address: &IpAddr) -> Result<Self, Failure> {
        let mut text = [0; MAX_TEXT];
        // SAFETY: the text has the given length, with the zero at its end.
        let end = unsafe { idf_sys::ipaddr_ntoa_r(address, text.as_mut_ptr(), MAX_TEXT as i32) };
        if end.is_null() { Err(Failure::Connect) } else { Ok(Self(text)) }
    }

    pub fn text(&self) -> &CStr {
        // SAFETY: `from` has written a zero at the end, and the text lives as long as `self`.
        unsafe { CStr::from_ptr(self.0.as_ptr()) }
    }
}

/// Takes over the search.
fn wait(search: Shared, wanted: impl Fn() -> bool) -> Result<IpAddr, Failure> {
    // SAFETY: nobody else frees the search before the state is `GIVEN_UP`.
    let state = unsafe { &(*search)[0].state };
    let start = task::now_ms();
    let failure = loop {
        if state.load(Ordering::Acquire) == ANSWERED {
            // SAFETY: made from a box, and `answer` is through with it.
            let [search] = *unsafe { Box::from_raw(search) };
            return search.address.into_inner().ok_or(Failure::Connect);
        }
        if !wanted() {
            break Failure::Stopped;
        }
        if task::now_ms() - start >= TIMEOUT_MS {
            break Failure::Timeout;
        }
        task::sleep_ms(SLICE_MS);
    };
    if state.swap(GIVEN_UP, Ordering::AcqRel) == ANSWERED {
        // SAFETY: as above.
        drop(unsafe { Box::from_raw(search) });
    }
    Err(failure)
}

/// Runs in the task of the network, the only one that may ask for names.
unsafe extern "C" fn ask(order: *mut c_void) -> i32 {
    // SAFETY: `find` passes an order and waits for the end of this function.
    let order = unsafe { &mut *order.cast::<Order<'_>>() };
    let (name, search) = (order.name.as_ptr(), order.search.cast());
    // SAFETY: the name is copied, the address is written during the call. The search lives until
    // `answer` was called, which happens once if the code is `ERR_INPROGRESS`, and never otherwise.
    let code =
        unsafe { idf_sys::dns_gethostbyname(name, &mut order.address, Some(answer), search) };
    order.code = code.into();
    idf_sys::ESP_OK
}

/// Called by the task of the network, without an address when there is none.
unsafe extern "C" fn answer(_: *const c_char, address: *const IpAddr, search: *mut c_void) {
    let search: Shared = search.cast();
    // SAFETY: the search exists, and its address is ours up to the change of the state.
    let state = unsafe {
        *(*search)[0].address.get() = address.as_ref().copied();
        (*search)[0].state.swap(ANSWERED, Ordering::AcqRel)
    };
    if state == GIVEN_UP {
        // SAFETY: made from a box, and the other side is through with it.
        drop(unsafe { Box::from_raw(search) });
    }
}
