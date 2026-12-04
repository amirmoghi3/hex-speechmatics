//! A WebSocket for one Speechmatics session, over the platform's TLS and the
//! proxy the computer uses, as every other Hex request goes
//! ([`crate::net`]). The socket is non-blocking once it is open, so a session
//! thread can send audio and read transcripts without either waiting on the
//! other.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use native_tls::{TlsConnector, TlsStream};
use tungstenite::{ClientRequestBuilder, Error, Message, WebSocket};

/// How long opening a socket, a tunnel, or the TLS handshake may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a write may stay blocked before the session gives up on it: audio
/// is small, so a socket that cannot take it for this long is gone.
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);
/// How long a blocked write is left before it is tried again.
const WRITE_RETRY: Duration = Duration::from_millis(2);

/// One session's socket, as its thread drives it. A test can stand in for a
/// connection to Speechmatics.
pub(crate) trait Socket: Send {
    /// The next text message, or `None` when none has arrived yet.
    fn poll(&mut self) -> Result<Option<String>, String>;
    /// Sends a message and waits for the socket to take it.
    fn send_text(&mut self, text: &str) -> Result<(), String>;
    /// Sends audio and waits for the socket to take it.
    fn send_binary(&mut self, audio: &[u8]) -> Result<(), String>;
    /// Ends the session. A failure here is not worth reporting: the session is
    /// over either way.
    fn close(&mut self);
}

/// A WebSocket to Speechmatics.
pub(crate) struct Connection {
    socket: WebSocket<TlsStream<TcpStream>>,
}

impl Connection {
    /// Opens `url` (a `wss://` address) with `key` as its bearer token.
    pub(crate) fn connect(url: &str, key: &str) -> Result<Self, String> {
        let parsed = url::Url::parse(url)
            .map_err(|_| "Speechmatics' Realtime address is invalid.".to_owned())?;
        if parsed.scheme() != "wss" {
            return Err("Speechmatics' Realtime address must be a wss:// address.".into());
        }
        let host = parsed
            .host_str()
            .ok_or_else(|| "Speechmatics' Realtime address names no host.".to_owned())?
            .to_owned();
        let port = parsed.port().unwrap_or(443);
        let stream = open(&host, port)?;
        stream
            .set_read_timeout(Some(CONNECT_TIMEOUT))
            .and_then(|()| stream.set_write_timeout(Some(CONNECT_TIMEOUT)))
            .map_err(|_| "Could not reach Speechmatics.".to_owned())?;
        let connector =
            TlsConnector::new().map_err(|_| "This computer's secure connection support failed.")?;
        let tls = connector.connect(host.as_str(), stream).map_err(|_| {
            "The secure connection to Speechmatics failed or its certificate isn't trusted."
                .to_owned()
        })?;
        let uri = parsed.as_str().parse().map_err(|_| {
            "Speechmatics' Realtime address is not one this computer can use.".to_owned()
        })?;
        let request =
            ClientRequestBuilder::new(uri).with_header("Authorization", format!("Bearer {key}"));
        // Both handshakes run on a blocking socket, so neither can be
        // interrupted half-way through.
        let (mut socket, _) =
            tungstenite::client::client(request, tls).map_err(handshake_failure)?;
        // Nothing has to block from here on: the session thread polls instead,
        // so sending audio never waits on a transcript and reading one never
        // waits on audio.
        socket
            .get_mut()
            .get_mut()
            .set_nonblocking(true)
            .map_err(|_| "Could not reach Speechmatics.".to_owned())?;
        Ok(Self { socket })
    }

    /// Writes a message, waiting for a socket that is briefly full. A
    /// non-blocking socket can refuse the write or the flush; tungstenite keeps
    /// whatever it could not send, so flushing again finishes it.
    fn send(&mut self, message: Message) -> Result<(), String> {
        if let Err(error) = self.socket.write(message)
            && !blocked(&error)
        {
            return Err(describe(error));
        }
        let deadline = Instant::now() + WRITE_TIMEOUT;
        loop {
            match self.socket.flush() {
                Ok(()) => return Ok(()),
                Err(error) if blocked(&error) && Instant::now() < deadline => {
                    std::thread::sleep(WRITE_RETRY);
                }
                Err(error) => return Err(describe(error)),
            }
        }
    }
}

/// Whether an error is only "the socket would block", which a poll takes as
/// "nothing yet" and a write as "try again".
fn blocked(error: &Error) -> bool {
    matches!(error, Error::Io(io) if io.kind() == std::io::ErrorKind::WouldBlock)
}

impl Socket for Connection {
    fn poll(&mut self) -> Result<Option<String>, String> {
        match self.socket.read() {
            Ok(Message::Text(text)) => Ok(Some(text.as_str().to_owned())),
            // A ping's pong is queued by the read, and the next send flushes it.
            Ok(Message::Binary(_) | Message::Ping(_) | Message::Pong(_) | Message::Frame(_)) => {
                Ok(None)
            }
            Ok(Message::Close(_)) => Err("Speechmatics closed the session.".into()),
            Err(error) if blocked(&error) => Ok(None),
            Err(error) => Err(describe(error)),
        }
    }

    fn send_text(&mut self, text: &str) -> Result<(), String> {
        self.send(Message::Text(text.into()))
    }

    fn send_binary(&mut self, audio: &[u8]) -> Result<(), String> {
        self.send(Message::binary(audio.to_vec()))
    }

    fn close(&mut self) {
        let _ = self.socket.close(None);
        let _ = self.socket.flush();
    }
}

/// A TCP connection to `host:port`, through the computer's proxy when it has
/// one for this address.
fn open(host: &str, port: u16) -> Result<TcpStream, String> {
    match crate::net::proxy_for(&format!("https://{host}:{port}/")) {
        Some(proxy) if proxy.protocol() == ureq::ProxyProtocol::Http => tunnel(host, port, &proxy),
        Some(_) => Err("The proxy this computer uses is one Hex can't tunnel through.".into()),
        None => connect(host, port),
    }
}

/// A direct TCP connection, tried on each address the name resolves to.
fn connect(host: &str, port: u16) -> Result<TcpStream, String> {
    let addresses = (host, port)
        .to_socket_addrs()
        .map_err(|_| "Speechmatics' name couldn't be looked up (DNS).".to_owned())?
        .collect::<Vec<SocketAddr>>();
    let mut failure = "Speechmatics refused the connection.".to_owned();
    for address in addresses {
        match TcpStream::connect_timeout(&address, CONNECT_TIMEOUT) {
            Ok(stream) => return Ok(stream),
            Err(error) => failure = format!("Could not reach Speechmatics ({error})."),
        }
    }
    Err(failure)
}

/// Asks the proxy to open a tunnel to `host:port` and hands back the socket
/// inside it.
fn tunnel(host: &str, port: u16, proxy: &ureq::Proxy) -> Result<TcpStream, String> {
    let proxy_port = proxy.port();
    let mut stream = connect(proxy.host(), proxy_port)?;
    stream
        .write_all(connect_request(host, port, proxy).as_bytes())
        .map_err(|_| "The proxy closed the connection.".to_owned())?;
    let status = read_status(&mut stream)?;
    if status.starts_with("HTTP/1.1 200") || status.starts_with("HTTP/1.0 200") {
        return Ok(stream);
    }
    Err(if status.contains(" 407") {
        "The proxy needs a sign-in Hex can't give.".to_owned()
    } else {
        format!("The proxy refused the tunnel ({}).", status_line(&status))
    })
}

/// The CONNECT request that asks a proxy for a tunnel, with its credentials
/// when the computer's settings carry them.
fn connect_request(host: &str, port: u16, proxy: &ureq::Proxy) -> String {
    let mut request = format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n");
    if let Some(authorization) = proxy_authorization(proxy) {
        request.push_str(&format!("Proxy-Authorization: {authorization}\r\n"));
    }
    request.push_str("\r\n");
    request
}

/// `Proxy-Authorization` for a proxy whose address carries a sign-in.
fn proxy_authorization(proxy: &ureq::Proxy) -> Option<String> {
    let username = proxy.username()?.to_owned();
    let password = proxy.password().unwrap_or_default().to_owned();
    Some(format!(
        "Basic {}",
        basic(&format!("{username}:{password}"))
    ))
}

/// The status line a proxy answered with, read one byte at a time so nothing
/// after it is consumed: the tunnel carries the TLS handshake next.
fn read_status(stream: &mut TcpStream) -> Result<String, String> {
    let mut status = Vec::new();
    let mut byte = [0u8; 1];
    while status.len() < 4096 {
        match stream.read(&mut byte) {
            Ok(0) => break,
            Ok(_) => {
                status.push(byte[0]);
                if status.ends_with(b"\r\n\r\n") || status.ends_with(b"\n\n") {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    if status.is_empty() {
        return Err("The proxy closed the connection.".into());
    }
    String::from_utf8(status).map_err(|_| "The proxy answered with something unreadable.".into())
}

/// The first line of a proxy's answer, for a message that names no credential.
fn status_line(status: &str) -> String {
    status
        .lines()
        .next()
        .unwrap_or("no answer")
        .trim()
        .chars()
        .take(80)
        .collect()
}

/// Base64 for a proxy's `user:password`, which is all Hex ever encodes.
fn basic(credentials: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = credentials.as_bytes();
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let block = u32::from(chunk[0]) << 16
            | u32::from(*chunk.get(1).unwrap_or(&0)) << 8
            | u32::from(*chunk.get(2).unwrap_or(&0));
        let characters = 1 + chunk.len();
        for index in 0..4 {
            let character = if index < characters {
                ALPHABET[((block >> (18 - 6 * index as u32)) & 0x3f) as usize] as char
            } else {
                '='
            };
            encoded.push(character);
        }
    }
    encoded
}

/// Why a handshake failed. An interrupted handshake means the socket would
/// block, which it cannot here: it is still blocking while it opens.
fn handshake_failure<Role>(error: tungstenite::HandshakeError<Role>) -> String
where
    Role: tungstenite::handshake::HandshakeRole,
{
    match error {
        tungstenite::HandshakeError::Failure(error) => describe(error),
        tungstenite::HandshakeError::Interrupted(_) => "Could not connect to Speechmatics.".into(),
    }
}

/// Why a socket or handshake failed, in a person's words. The API key is in no
/// message tungstenite reports, and none is added here.
fn describe(error: Error) -> String {
    match error {
        Error::Http(response)
            if response.status().as_u16() == 401 || response.status().as_u16() == 403 =>
        {
            "Speechmatics refused the key or this model. Check Settings › Labs.".into()
        }
        Error::Http(response) => format!("Speechmatics answered HTTP {}.", response.status()),
        Error::ConnectionClosed | Error::AlreadyClosed => "Speechmatics closed the session.".into(),
        Error::Protocol(_) => "Speechmatics ended the session unexpectedly.".into(),
        Error::Io(detail) => format!("Could not reach Speechmatics ({detail})."),
        Error::Tls(detail) => {
            format!("The secure connection to Speechmatics failed ({detail}).")
        }
        Error::Url(_) => "Speechmatics' Realtime address is invalid.".into(),
        _ => "Could not connect to Speechmatics.".into(),
    }
}

#[cfg(test)]
mod tests;
