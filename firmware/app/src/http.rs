//! Receives the requests of the web interface. The server has a task of its own and handles one
//! request at a time; the main loop answers them, so nothing else has to be shared.

use alloc::{
    borrow::ToOwned,
    boxed::Box,
    ffi::CString,
    string::{String, ToString},
    vec,
};
use core::{ffi::CStr, ptr};

use idf_sys::{ESP_FAIL, ESP_OK, HTTP_GET, HTTP_POST, HttpdReq, HttpdUri};
use log::warn;
use yoradio_web::{MAX_BODY, Method, POLICY, Request, Response};

use crate::{
    error::{Error, check},
    queue::{FOREVER, Queue},
};

/// The longest value of a header that matters, with the zero at its end.
const MAX_HEADER: usize = 64;

struct Channel {
    requests: Queue<Request>,
    responses: Queue<Response>,
}

pub struct Server(&'static Channel);

impl Server {
    /// To be called once, after the network has been set up.
    pub fn start() -> Result<Self, Error> {
        let channel = Channel { requests: Queue::new(1)?, responses: Queue::new(1)? };
        // The server never stops.
        let channel: &'static Channel = Box::leak(Box::new(channel));
        let mut server = ptr::null_mut();
        // SAFETY: the handle is written during the call.
        check("httpd_start", unsafe { idf_sys::yoradio_http_start(&mut server) })?;
        for method in [HTTP_GET, HTTP_POST] {
            let uri = HttpdUri {
                uri: c"/*".as_ptr(),
                method,
                handler: Some(handle),
                user_ctx: ptr::from_ref(channel).cast_mut().cast(),
            };
            // SAFETY: the server runs and copies the structure; the channel is never freed.
            check("httpd_register_uri_handler", unsafe {
                idf_sys::httpd_register_uri_handler(server, &uri)
            })?;
        }
        Ok(Self(channel))
    }

    /// Does not wait. Every request needs a call of `respond`.
    pub fn request(&self) -> Option<Request> {
        self.0.requests.receive(0)
    }

    pub fn respond(&self, response: Response) {
        // There is room: the server waits for this one before it takes the next request.
        if self.0.responses.send(response, 0).is_err() {
            warn!("web interface: nobody waits for the answer");
        }
    }
}

/// Called by the task of the server. An error closes the connection.
unsafe extern "C" fn handle(raw: *mut HttpdReq) -> i32 {
    // SAFETY: the server passes a request that is valid until the end of this function.
    let (method, context) = unsafe { ((*raw).method, (*raw).user_ctx) };
    // SAFETY: `start` has put a channel there that is never freed.
    let channel = unsafe { &*context.cast::<Channel>() };
    let method = if method == HTTP_GET as i32 { Method::Get } else { Method::Post };
    let Some(request) = read(raw, method) else { return ESP_FAIL };
    if channel.requests.send(request, FOREVER).is_err() {
        return ESP_FAIL;
    }
    let Some(response) = channel.responses.receive(FOREVER) else { return ESP_FAIL };
    match send(raw, &response) {
        Ok(()) => ESP_OK,
        Err(error) => {
            warn!("web interface: {error}");
            ESP_FAIL
        }
    }
}

/// `None` when the request is too long or the browser has gone.
fn read(raw: *mut HttpdReq, method: Method) -> Option<Request> {
    // SAFETY: the request is valid, its address is a C string inside of it.
    let (path, length) =
        unsafe { (CStr::from_ptr((&raw const (*raw).uri).cast()), (*raw).content_len) };
    let path = path.to_str().ok()?.split('?').next()?.to_owned();
    if length > MAX_BODY {
        return None;
    }
    let mut body = vec![0u8; length];
    let mut filled = 0;
    while filled < length {
        let rest = &mut body[filled..];
        // SAFETY: the request is valid and the buffer has the given size.
        let count = unsafe { idf_sys::httpd_req_recv(raw, rest.as_mut_ptr().cast(), rest.len()) };
        filled += usize::try_from(count).ok().filter(|&count| count > 0)?;
    }
    let (host, content_type) = (header(raw, c"Host"), header(raw, c"Content-Type"));
    Some(Request { method, path, host, content_type, body })
}

/// Empty when it is missing or longer than the ones that are accepted.
fn header(raw: *mut HttpdReq, name: &CStr) -> String {
    let mut value = [0u8; MAX_HEADER];
    // SAFETY: the request is valid, the name is a C string and the buffer has the given size.
    let code = unsafe {
        idf_sys::httpd_req_get_hdr_value_str(
            raw,
            name.as_ptr(),
            value.as_mut_ptr().cast(),
            MAX_HEADER,
        )
    };
    if code != ESP_OK {
        return String::new();
    }
    CStr::from_bytes_until_nul(&value).map(|v| v.to_string_lossy().to_string()).unwrap_or_default()
}

fn send(raw: *mut HttpdReq, response: &Response) -> Result<(), Error> {
    let text = |text: &str| CString::new(text).map_err(|_| Error::OutOfMemory);
    let status = text(response.status.line())?;
    let content_type = text(response.content_type)?;
    let policy = text(POLICY)?;
    // SAFETY: the request is valid; the server keeps the pointers until the response is sent,
    // which happens below, before the strings are freed. This is true for all these calls.
    check("httpd_resp_set_status", unsafe {
        idf_sys::httpd_resp_set_status(raw, status.as_ptr())
    })?;
    // SAFETY: see above.
    check("httpd_resp_set_type", unsafe {
        idf_sys::httpd_resp_set_type(raw, content_type.as_ptr())
    })?;
    for (name, value) in
        [(c"Content-Security-Policy", policy.as_c_str()), (c"Cache-Control", c"no-cache")]
    {
        // SAFETY: see above.
        check("httpd_resp_set_hdr", unsafe {
            idf_sys::httpd_resp_set_hdr(raw, name.as_ptr(), value.as_ptr())
        })?;
    }
    // SAFETY: see above; the body has the given size.
    check("httpd_resp_send", unsafe {
        idf_sys::httpd_resp_send(raw, response.body.as_ptr().cast(), response.body.len() as isize)
    })
}
