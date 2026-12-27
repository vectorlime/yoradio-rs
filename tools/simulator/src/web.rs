//! Serves the web interface to browsers on this computer.

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    sync::mpsc::{Receiver, Sender, channel},
    thread,
    time::Duration,
};

use anyhow::{Context, Result, bail};
use yoradio_net::wifi::Network;
use yoradio_ui::{library::Podcast, playlist::Station};
use yoradio_weather::Place;
use yoradio_web::{Host, MAX_BODY, Method, POLICY, Request, Response};

const PORT: u16 = 8080;
const TIMEOUT: Duration = Duration::from_secs(5);
/// Of the request line and the headers together.
const MAX_HEAD: u64 = 16 * 1024;

/// A request with the way back to the browser.
pub struct Question {
    pub request: Request,
    pub reply: Sender<Response>,
}

/// Keeps the changes until the window is closed.
#[derive(Default)]
pub struct Memory {
    networks: Vec<Network>,
    pub place: Option<Place>,
}

impl Host for Memory {
    /// The interface has them already.
    fn save_stations(&mut self, _: &[Station]) -> bool {
        true
    }

    fn save_podcasts(&mut self, _: &[Podcast]) -> bool {
        true
    }

    fn networks(&self) -> Vec<Network> {
        self.networks.clone()
    }

    fn save_networks(&mut self, networks: Vec<Network>) -> bool {
        self.networks = networks;
        true
    }

    fn place(&self) -> Option<Place> {
        self.place.clone()
    }

    fn save_place(&mut self, place: Option<Place>) -> bool {
        self.place = place;
        true
    }
}

/// The questions arrive in the returned channel.
pub fn start() -> Result<Receiver<Question>> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, PORT))
        .with_context(|| format!("port {PORT} for the web interface"))?;
    println!("web interface: http://localhost:{PORT}");
    let (sender, receiver) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let sender = sender.clone();
            // A browser opens connections in advance: one must not wait for the other.
            thread::spawn(move || {
                if let Err(error) = stream.map_err(Into::into).and_then(|s| serve(&s, &sender)) {
                    println!("web interface: {error:#}");
                }
            });
        }
    });
    Ok(receiver)
}

/// Answers one request; the browser opens a new connection for the next one.
fn serve(stream: &TcpStream, sender: &Sender<Question>) -> Result<()> {
    stream.set_read_timeout(Some(TIMEOUT))?;
    let Some(request) = read(stream)? else { return Ok(()) };
    let (reply, answer) = channel();
    sender.send(Question { request, reply })?;
    let Response { status, content_type, body } = answer.recv()?;
    let mut stream = stream;
    write!(
        stream,
        "HTTP/1.1 {}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
         Content-Security-Policy: {POLICY}\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n",
        status.line(),
        body.len()
    )?;
    stream.write_all(&body)?;
    Ok(())
}

/// `None` when the browser has not used the connection.
fn read(stream: &TcpStream) -> Result<Option<Request>> {
    let mut reader = BufReader::new(stream).take(MAX_HEAD);
    let mut line = String::new();
    match reader.read_line(&mut line) {
        Ok(0) => return Ok(None),
        Err(error)
            if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) =>
        {
            return Ok(None);
        }
        result => result?,
    };
    let mut words = line.split(' ');
    let method = match words.next() {
        Some("GET") => Method::Get,
        Some("POST") => Method::Post,
        _ => bail!("unknown request {line:?}"),
    };
    let target = words.next().context("no path")?;
    let path = target.split('?').next().unwrap_or_default().to_owned();
    let (mut host, mut content_type, mut length) = (String::new(), String::new(), 0);
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            bail!("the headers have no end");
        }
        let Some((name, value)) = line.trim_end().split_once(':') else { break };
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "host" => value.clone_into(&mut host),
            "content-type" => value.clone_into(&mut content_type),
            "content-length" => length = value.parse()?,
            _ => {}
        }
    }
    if length > MAX_BODY {
        bail!("a body of {length} bytes");
    }
    let mut body = vec![0; length];
    reader.into_inner().read_exact(&mut body)?;
    Ok(Some(Request { method, path, host, content_type, body }))
}
