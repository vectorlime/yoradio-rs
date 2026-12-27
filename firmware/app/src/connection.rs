//! Connections of ESP-IDF, encrypted or not. The certificate of a station is checked with
//! the list of ESP-IDF, but only for the display: it plays in any case.

use core::{
    ffi::{CStr, c_int, c_void},
    fmt,
    ptr::{self, NonNull},
};

use idf_sys::{
    ESP_TLS_ERR_SSL_WANT_READ, ESP_TLS_ERR_SSL_WANT_WRITE, ESP_TLS_HANDSHAKE, ESP_TLS_INIT, EspTls,
    EspTlsCfg, MBEDTLS_SSL_VERIFY_OPTIONAL, MBEDTLS_X509_BADCERT_NOT_TRUSTED, MbedtlsSslConfig,
    MbedtlsX509Crt, POLLERR, POLLHUP, POLLIN, POLLOUT, Pollfd,
};
use yoradio_memory::{OutOfMemory, composed};
use yoradio_net::{Url, station};

use crate::{address::Address, task};

const TIMEOUT_MS: u32 = 10_000;
/// Time between two looks at whether the data is still wanted.
const SLICE_MS: u32 = 100;

/// ESP-IDF logs the details itself.
#[derive(Debug)]
pub enum Failure {
    OutOfMemory,
    Connect,
    /// The return value of the call.
    Read(i32),
    Write(i32),
    Timeout,
    /// The data is not wanted any more.
    Stopped,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfMemory => f.write_str("out of memory"),
            Self::Connect => f.write_str("cannot connect"),
            Self::Read(code) => write!(f, "receiving failed: {code}"),
            Self::Write(code) => write!(f, "sending failed: {code}"),
            Self::Timeout => f.write_str("the station is silent"),
            Self::Stopped => f.write_str("stopped"),
        }
    }
}

impl From<OutOfMemory> for Failure {
    fn from(OutOfMemory: OutOfMemory) -> Self {
        Self::OutOfMemory
    }
}

/// Whoever waits for the data.
pub trait Audience {
    /// Whether the data is still wanted.
    fn wants_more(&self) -> bool;
}

pub struct Connection<A> {
    tls: NonNull<EspTls>,
    socket: i32,
    protected: bool,
    audience: A,
}

impl<A: Audience> Connection<A> {
    /// Ends early once the audience wants no more.
    pub fn open(url: &Url, audience: A) -> Result<Self, Failure> {
        let name = composed(format_args!("{}\0", url.host))?;
        let name = CStr::from_bytes_with_nul(name.as_bytes()).map_err(|_| Failure::Connect)?;
        let address = Address::find(name, || audience.wants_more())?;
        // SAFETY: has no preconditions.
        let tls = NonNull::new(unsafe { idf_sys::esp_tls_init() }).ok_or(Failure::OutOfMemory)?;
        // From here on dropping it cleans up.
        let mut connection = Self { tls, socket: -1, protected: false, audience };
        let mut config = EspTlsCfg {
            is_plain_tcp: !url.tls,
            // The socket stays like this: reading and writing never wait by themselves.
            non_block: true,
            timeout_ms: SLICE_MS as i32,
            // The certificate is made out to the name, and the server may have several of them.
            common_name: name.as_ptr(),
            crt_bundle_attach: Some(check_certificate),
            ..Default::default()
        };
        let start = task::now_ms();
        let mut open = connection.go_on(&address, url.port, &config)?;
        // SAFETY: the connection exists, the socket is written during the call.
        let code =
            unsafe { idf_sys::esp_tls_get_conn_sockfd(tls.as_ptr(), &mut connection.socket) };
        if code != idf_sys::ESP_OK {
            return Err(Failure::Connect);
        }
        if !connection.shakes_hands() {
            // Also when it is open: without encryption that is said before the server has answered.
            let ready = connection.wait(POLLOUT, start)?;
            if ready & (POLLERR | POLLHUP) != 0 {
                return Err(Failure::Connect);
            }
        }
        // Otherwise ESP-IDF would wait for the server itself, and that works only once.
        config.non_block = false;
        while !open {
            open = connection.go_on(&address, url.port, &config)?;
            if !open {
                connection.wait(POLLIN, start)?;
            }
        }
        connection.protected = url.tls && has_valid_certificate(tls);
        Ok(connection)
    }

    /// The next step to an open connection; returns whether it is open.
    fn go_on(&self, address: &Address, port: u16, config: &EspTlsCfg) -> Result<bool, Failure> {
        let address = address.text();
        // SAFETY: the address has the given length, everything is only used during the call.
        let result = unsafe {
            idf_sys::esp_tls_conn_new_async(
                address.as_ptr(),
                address.count_bytes() as i32,
                i32::from(port),
                config,
                self.tls.as_ptr(),
            )
        };
        if result < 0 { Err(Failure::Connect) } else { Ok(result == 1) }
    }

    /// The server has answered and the encryption is being agreed on, or that is done.
    fn shakes_hands(&self) -> bool {
        let mut state = ESP_TLS_INIT;
        // SAFETY: the connection exists, the state is written during the call.
        let code = unsafe { idf_sys::esp_tls_get_conn_state(self.tls.as_ptr(), &mut state) };
        code == idf_sys::ESP_OK && state >= ESP_TLS_HANDSHAKE
    }

    /// Until the socket is ready for one of the `events`, but not longer than `TIMEOUT_MS` after
    /// `start`. Returns what has happened.
    fn wait(&self, events: i32, start: u64) -> Result<i32, Failure> {
        while self.audience.wants_more() {
            let mut socket = Pollfd { fd: self.socket, events: events as i16, revents: 0 };
            // SAFETY: one entry, written during the call.
            match unsafe { idf_sys::lwip_poll(&mut socket, 1, SLICE_MS as i32) } {
                0 if task::now_ms() - start >= u64::from(TIMEOUT_MS) => {
                    return Err(Failure::Timeout);
                }
                0 => {}
                code if code < 0 => return Err(Failure::Read(code)),
                // Data, or an error that the next call will return.
                _ => return Ok(i32::from(socket.revents)),
            }
        }
        Err(Failure::Stopped)
    }

    /// Waits when an encrypted connection has `count` for more to come or to go out; false when
    /// that is something else.
    fn waited(&self, count: isize, start: u64) -> Result<bool, Failure> {
        match count as i32 {
            ESP_TLS_ERR_SSL_WANT_READ => self.wait(POLLIN, start)?,
            ESP_TLS_ERR_SSL_WANT_WRITE => self.wait(POLLOUT, start)?,
            _ => return Ok(false),
        };
        Ok(true)
    }
}

impl<A: Audience> station::Connection for Connection<A> {
    type Error = Failure;

    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, Failure> {
        let start = task::now_ms();
        // SAFETY: the connection is open. Decrypted data does not show at the socket.
        if unsafe { idf_sys::esp_tls_get_bytes_avail(self.tls.as_ptr()) } <= 0 {
            self.wait(POLLIN, start)?;
        }
        loop {
            // SAFETY: the connection is open, the buffer has the given length.
            let count = unsafe {
                idf_sys::esp_tls_conn_read(
                    self.tls.as_ptr(),
                    buffer.as_mut_ptr().cast(),
                    buffer.len(),
                )
            };
            if let Ok(count) = usize::try_from(count) {
                return Ok(count);
            }
            // Encrypted data can be used only when a whole record is there.
            if !self.waited(count, start)? {
                return Err(Failure::Read(count as i32));
            }
        }
    }

    fn write_all(&mut self, mut data: &[u8]) -> Result<(), Failure> {
        let start = task::now_ms();
        while !data.is_empty() {
            // SAFETY: the connection is open, the data has the given length.
            let count = unsafe {
                idf_sys::esp_tls_conn_write(self.tls.as_ptr(), data.as_ptr().cast(), data.len())
            };
            match usize::try_from(count) {
                Ok(count) if count > 0 => data = data.get(count..).unwrap_or_default(),
                _ if self.waited(count, start)? => {}
                _ => return Err(Failure::Write(count as i32)),
            }
        }
        Ok(())
    }

    fn protected(&self) -> bool {
        self.protected
    }
}

/// Prepares the check of the certificate; called by `esp_tls_conn_new_async`.
unsafe extern "C" fn check_certificate(config: *mut c_void) -> i32 {
    let tls: *mut MbedtlsSslConfig = config.cast();
    // SAFETY: the caller passes the configuration of the new connection.
    unsafe {
        let code = idf_sys::esp_crt_bundle_attach(config);
        idf_sys::mbedtls_ssl_conf_authmode(tls, MBEDTLS_SSL_VERIFY_OPTIONAL as c_int);
        idf_sys::mbedtls_ssl_conf_verify(tls, Some(judge), ptr::null_mut());
        code
    }
}

/// The check of ESP-IDF, which would end the connection by itself, without its last word.
unsafe extern "C" fn judge(
    context: *mut c_void,
    certificate: *mut MbedtlsX509Crt,
    depth: c_int,
    flags: *mut u32,
) -> c_int {
    // SAFETY: the arguments are passed on as they came.
    unsafe {
        if idf_sys::esp_crt_verify_callback(context, certificate, depth, flags) != 0 {
            *flags |= MBEDTLS_X509_BADCERT_NOT_TRUSTED as u32;
        }
    }
    0
}

fn has_valid_certificate(tls: NonNull<EspTls>) -> bool {
    // SAFETY: the connection is open and encrypted.
    unsafe {
        let context = idf_sys::esp_tls_get_ssl_context(tls.as_ptr());
        !context.is_null() && idf_sys::mbedtls_ssl_get_verify_result(context.cast()) == 0
    }
}

impl<A> Drop for Connection<A> {
    fn drop(&mut self) {
        // SAFETY: the structure exists and is not used any more. The result only says whether
        // the socket was still open.
        unsafe { idf_sys::esp_tls_conn_destroy(self.tls.as_ptr()) };
    }
}
