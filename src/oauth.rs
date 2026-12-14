use rand::{rngs::OsRng, RngCore};
use reqwest::blocking::Client;
use serde::Deserialize;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;
use url::Url;
use zeroize::{Zeroize, ZeroizeOnDrop};

pub const REDIRECT: &str = "http://localhost:8765";
const AUTHORIZE: &str = "https://oauth.onshape.com/oauth/authorize";
const TOKEN: &str = "https://oauth.onshape.com/oauth/token";
type Result<T> = std::result::Result<T, String>;

#[derive(Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Token {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: u64,
    token_type: String,
}

pub fn authorization_url(client: &str, state: &str) -> Url {
    let mut url = Url::parse(AUTHORIZE).expect("constant URL");
    url.query_pairs_mut().extend_pairs([
        ("response_type", "code"), ("client_id", client),
        ("redirect_uri", REDIRECT), ("state", state),
    ]);
    url
}

fn new_state() -> Result<String> {
    let mut random = [0u8; 32];
    OsRng.try_fill_bytes(&mut random).map_err(|_| "Secure random generator unavailable.")?;
    Ok(random.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn callback_code(target: &str, expected: &str) -> Result<String> {
    if !target.starts_with("/?") || target.contains('#') {
        return Err("Invalid callback target.".into());
    }
    let url = Url::parse(&format!("http://localhost:8765{target}"))
        .map_err(|_| "Invalid callback target.")?;
    let mut state = None;
    let mut code = None;
    let mut denied = false;
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "state" if state.is_none() => state = Some(value.into_owned()),
            "code" if code.is_none() => code = Some(value.into_owned()),
            "state" | "code" => return Err("Duplicate OAuth parameter.".into()),
            "error" => denied = true,
            _ => {}
        }
    }
    if !state.as_ref().is_some_and(|s| bool::from(s.as_bytes().ct_eq(expected.as_bytes()))) {
        return Err("Invalid OAuth state.".into());
    }
    if denied {
        return Err("Onshape authorization denied.".into());
    }
    code.filter(|s| !s.is_empty()).ok_or_else(|| "Missing authorization code.".into())
}

fn read_line_limited(reader: &mut impl BufRead, remaining: &mut usize) -> Result<String> {
    let mut bytes = Vec::new();
    loop {
        let available = reader.fill_buf().map_err(|_| "Invalid browser request.")?;
        if available.is_empty() || *remaining == 0 {
            return Err("Incomplete browser request.".into());
        }
        let count = available.iter().position(|b| *b == b'\n')
            .map_or(available.len(), |i| i + 1).min(*remaining);
        let done = available[count - 1] == b'\n';
        bytes.extend_from_slice(&available[..count]);
        reader.consume(count);
        *remaining -= count;
        if done {
            return String::from_utf8(bytes).map_err(|_| "Invalid browser request.".into());
        }
    }
}

fn receive_request(stream: &mut TcpStream, port: u16, state: &str) -> Result<String> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let mut reader = BufReader::new(&mut *stream);
    let mut remaining = 8192;
    let first = read_line_limited(&mut reader, &mut remaining)?;
    let fields: Vec<_> = first.split_whitespace().collect();
    if fields.len() != 3 || fields[0] != "GET" || !matches!(fields[2], "HTTP/1.1" | "HTTP/1.0") {
        return Err("Invalid browser request.".into());
    }
    let mut host = None;
    loop {
        let line = read_line_limited(&mut reader, &mut remaining)?;
        if line == "\r\n" || line == "\n" { break; }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("host") {
                if host.is_some() { return Err("Duplicate host.".into()); }
                host = Some(value.trim().to_ascii_lowercase());
            }
        }
    }
    if host.as_deref() != Some(format!("localhost:{port}").as_str()) {
        return Err("Invalid callback host.".into());
    }
    callback_code(fields[1], state)
}

fn respond(stream: &mut TcpStream, ok: bool) {
    let (status, body) = if ok {
        ("200 OK", "Authorization received. Return to Onshape Login.")
    } else {
        ("400 Bad Request", "Authorization not accepted.")
    };
    let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len());
}

fn wait_for_callback(listener: TcpListener, state: &str, timeout: Duration) -> Result<String> {
    let port = listener.local_addr().map_err(|_| "Callback unavailable.")?.port();
    listener.set_nonblocking(true).map_err(|_| "Callback unavailable.")?;
    let start = Instant::now();
    while start.elapsed() < timeout {
        match listener.accept() {
            Ok((mut stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let result = receive_request(&mut stream, port, state);
                respond(&mut stream, result.is_ok());
                match result {
                    Ok(code) => return Ok(code),
                    Err(error) if error == "Onshape authorization denied." => return Err(error),
                    _ => {}
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return Err("Callback listener failed.".into()),
        }
    }
    Err("Authorization timed out.".into())
}

pub fn login(client_id: &str, client_secret: &str, browser: impl FnOnce(&Url) -> Result<()>) -> Result<Token> {
    let state = new_state()?;
    let listener = TcpListener::bind(("127.0.0.1", 8765)).map_err(|_| "Local port 8765 is already in use.")?;
    browser(&authorization_url(client_id, &state))?;
    let code = zeroize::Zeroizing::new(wait_for_callback(listener, &state, Duration::from_secs(180))?);
    exchange(&[
        ("grant_type", "authorization_code"), ("client_id", client_id), ("client_secret", client_secret),
        ("code", code.as_str()), ("redirect_uri", REDIRECT),
    ])
}

pub fn refresh(client_id: &str, client_secret: &str, previous: &str) -> Result<Token> {
    exchange(&[
        ("grant_type", "refresh_token"), ("client_id", client_id), ("client_secret", client_secret),
        ("refresh_token", previous),
    ])
}

fn validate_token(token: Token) -> Result<Token> {
    if token.access_token.is_empty() || token.refresh_token.is_empty()
        || !token.token_type.eq_ignore_ascii_case("bearer") || !(1..=86400).contains(&token.expires_in) {
        return Err("Unexpected Onshape token response.".into());
    }
    Ok(token)
}

fn exchange(form: &[(&str, &str)]) -> Result<Token> {
    let client = Client::builder().https_only(true).redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30)).build().map_err(|_| "HTTPS client unavailable.")?;
    let response = client.post(TOKEN).form(form).send().map_err(|_| "Onshape token request failed.")?;
    if !response.status().is_success() {
        return Err(format!("Onshape token request failed (HTTP {}).", response.status().as_u16()));
    }
    let mut body = zeroize::Zeroizing::new(Vec::new());
    response.take(65_537).read_to_end(&mut body)
        .map_err(|_| "Onshape token response could not be read.")?;
    if body.len() > 65_536 { return Err("Onshape token response is too large.".into()); }
    let token: Token = serde_json::from_slice(&body).map_err(|_| "Unexpected Onshape token response.")?;
    validate_token(token)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authorize_fields() {
        let url = authorization_url("client&test", "nonce");
        let fields: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(url.host_str(), Some("oauth.onshape.com"));
        assert_eq!(fields["client_id"], "client&test");
        assert_eq!(fields["state"], "nonce");
        assert_eq!(fields["redirect_uri"], REDIRECT);
        assert_eq!(fields["response_type"], "code");
    }
    #[test]
    fn states_and_codes() {
        assert_eq!(callback_code("/?state=nonce&code=a%2Bb", "nonce").unwrap(), "a+b");
        for bad in ["/?state=bad&code=x", "/?code=x", "/?state=nonce&code=x&code=y",
            "/?state=nonce&state=nonce&code=x", "/?state=nonce&code=", "/bad?state=nonce&code=x",
            "/?state=nonce&error=access_denied", "/?state=nonce&code=x#fragment"] {
            assert!(callback_code(bad, "nonce").is_err());
        }
    }
    #[test]
    fn secure_state() {
        let a = new_state().unwrap();
        assert_eq!(a.len(), 64);
        assert_ne!(a, new_state().unwrap());
    }
    #[test]
    fn actual_loopback_rejects_bad_state() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let client = std::thread::spawn(move || {
            use std::io::Read;
            for (state, status) in [("bad", "400"), ("nonce", "200")] {
                let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
                stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                write!(stream, "GET /?state={state}&code=abc HTTP/1.1\r\nHost: localhost:{port}\r\n\r\n").unwrap();
                let mut response = String::new();
                stream.read_to_string(&mut response).unwrap();
                assert!(response.starts_with(&format!("HTTP/1.1 {status}")));
            }
        });
        assert_eq!(wait_for_callback(listener, "nonce", Duration::from_secs(5)).unwrap(), "abc");
        client.join().unwrap();
    }
    #[test]
    fn token_validation() {
        let good = r#"{"access_token":"a","refresh_token":"r","expires_in":3600,"token_type":"Bearer"}"#;
        assert!(validate_token(serde_json::from_str(good).unwrap()).is_ok());
        let bad = good.replace("3600", "0");
        assert!(validate_token(serde_json::from_str(&bad).unwrap()).is_err());
        assert!(serde_json::from_str::<Token>(r#"{"access_token":"a"}"#).is_err());
    }
}
