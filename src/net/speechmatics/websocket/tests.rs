use super::*;

fn proxy(address: &str) -> ureq::Proxy {
    ureq::Proxy::new(address).expect("a proxy address Hex can use")
}

#[test]
fn a_tunnel_request_names_the_destination() {
    assert_eq!(
        connect_request(
            "global.rt.speechmatics.com",
            443,
            &proxy("http://proxy.corp:3128")
        ),
        "CONNECT global.rt.speechmatics.com:443 HTTP/1.1\r\n\
         Host: global.rt.speechmatics.com:443\r\n\r\n"
    );
}

#[test]
fn a_proxy_with_a_sign_in_sends_it_as_basic_auth() {
    let signed_in = proxy("http://me:secret@proxy.corp:3128");
    assert_eq!(
        proxy_authorization(&signed_in).as_deref(),
        Some("Basic bWU6c2VjcmV0")
    );
    assert_eq!(
        connect_request("rt.example.com", 443, &signed_in),
        "CONNECT rt.example.com:443 HTTP/1.1\r\n\
         Host: rt.example.com:443\r\n\
         Proxy-Authorization: Basic bWU6c2VjcmV0\r\n\r\n"
    );
    // A user with no password still authenticates.
    assert_eq!(
        proxy_authorization(&proxy("http://me@proxy.corp:3128")).as_deref(),
        Some("Basic bWU6")
    );
    assert_eq!(proxy_authorization(&proxy("http://proxy.corp:3128")), None);
}

#[test]
fn base64_pads_to_a_multiple_of_four() {
    assert_eq!(basic(""), "");
    assert_eq!(basic("f"), "Zg==");
    assert_eq!(basic("fo"), "Zm8=");
    assert_eq!(basic("foo"), "Zm9v");
    assert_eq!(basic("foob"), "Zm9vYg==");
    assert_eq!(basic("fooba"), "Zm9vYmE=");
    assert_eq!(basic("foobar"), "Zm9vYmFy");
    assert_eq!(basic("me:secret"), "bWU6c2VjcmV0");
}

#[test]
fn a_status_line_is_shown_without_the_answer_that_followed_it() {
    assert_eq!(
        status_line("HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Agent: squid\r\n\r\n"),
        "HTTP/1.1 407 Proxy Authentication Required"
    );
    assert_eq!(status_line(""), "no answer");
}

#[test]
fn only_a_wss_address_is_dialled() {
    // A plain ws:// address would carry the API key unencrypted, and a
    // non-address is refused before any socket is opened.
    assert_eq!(
        refused("ws://global.rt.speechmatics.com/v2/"),
        "Speechmatics' Realtime address must be a wss:// address."
    );
    assert_eq!(
        refused("not a url"),
        "Speechmatics' Realtime address is invalid."
    );
    assert_eq!(
        refused("https://global.rt.speechmatics.com/v2/"),
        "Speechmatics' Realtime address must be a wss:// address."
    );
}

/// Why `connect` refused `url`, without opening a socket.
fn refused(url: &str) -> String {
    match Connection::connect(url, "key") {
        Ok(_) => panic!("{url} should not connect"),
        Err(failure) => failure,
    }
}
