//! Connections through the computer's network.

use std::{
    io::{self, ErrorKind, Read, Write},
    net::{TcpStream, ToSocketAddrs},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use rustls::{
    ClientConfig, ClientConnection, DigitallySignedStruct, RootCertStore, SignatureScheme,
    StreamOwned,
    client::{
        WebPkiServerVerifier,
        danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    },
    crypto::aws_lc_rs,
    pki_types::{CertificateDer, ServerName, UnixTime},
};
use yoradio_net::{Url, station};

const TIMEOUT: Duration = Duration::from_secs(10);

pub enum Connection {
    Plain(TcpStream),
    Tls(Box<StreamOwned<ClientConnection, TcpStream>>, Arc<Lenient>),
}

/// Checks the certificate, but only remembers the result: a station is played in any case.
#[derive(Debug)]
pub struct Lenient {
    strict: Arc<WebPkiServerVerifier>,
    valid: AtomicBool,
}

impl ServerCertVerifier for Lenient {
    fn verify_server_cert(
        &self,
        certificate: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let result =
            self.strict.verify_server_cert(certificate, intermediates, name, ocsp_response, now);
        self.valid.store(result.is_ok(), Ordering::Release);
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.strict.verify_tls12_signature(message, certificate, signature)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.strict.verify_tls13_signature(message, certificate, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.strict.supported_verify_schemes()
    }
}

fn connect(url: &Url) -> io::Result<TcpStream> {
    let mut result = Err(ErrorKind::HostUnreachable.into());
    for address in (url.host.as_str(), url.port).to_socket_addrs()? {
        result = TcpStream::connect_timeout(&address, TIMEOUT);
        if result.is_ok() {
            break;
        }
    }
    result
}

fn encrypt(stream: TcpStream, host: &str) -> io::Result<Connection> {
    let roots = RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    let provider = Arc::new(aws_lc_rs::default_provider());
    let strict =
        WebPkiServerVerifier::builder_with_provider(Arc::new(roots), Arc::clone(&provider))
            .build()
            .map_err(io::Error::other)?;
    let verifier = Arc::new(Lenient { strict, valid: AtomicBool::new(false) });
    let shared: Arc<dyn ServerCertVerifier> = verifier.clone();
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(io::Error::other)?
        .dangerous()
        .with_custom_certificate_verifier(shared)
        .with_no_client_auth();
    let name = ServerName::try_from(host.to_owned()).map_err(io::Error::other)?;
    let tls = ClientConnection::new(Arc::new(config), name).map_err(io::Error::other)?;
    Ok(Connection::Tls(Box::new(StreamOwned::new(tls, stream)), verifier))
}

impl Connection {
    pub fn open(url: &Url) -> io::Result<Self> {
        let stream = connect(url)?;
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        if url.tls { encrypt(stream, &url.host) } else { Ok(Self::Plain(stream)) }
    }
}

impl station::Connection for Connection {
    type Error = io::Error;

    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.read(buffer),
            Self::Tls(stream, _) => stream.read(buffer),
        }
    }

    fn write_all(&mut self, data: &[u8]) -> io::Result<()> {
        match self {
            Self::Plain(stream) => stream.write_all(data),
            Self::Tls(stream, _) => stream.write_all(data),
        }
    }

    /// The certificate arrives with the first answer.
    fn protected(&self) -> bool {
        match self {
            Self::Plain(_) => false,
            Self::Tls(_, verifier) => verifier.valid.load(Ordering::Acquire),
        }
    }
}
