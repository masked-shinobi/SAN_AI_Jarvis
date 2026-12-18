use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use reqwest::Url;
use sha2::{Digest, Sha256};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::timeout,
};

const GMAIL: &str = "https://www.googleapis.com/auth/gmail.readonly";
const MODIFY: &str = "https://www.googleapis.com/auth/gmail.modify";
const CALENDAR: &str = "https://www.googleapis.com/auth/calendar.events.readonly";
const TOKEN: &str = "https://oauth2.googleapis.com/token";
const FILE: &str = "Choose the Desktop app OAuth client JSON downloaded from Google Cloud.";
const LOOPBACK: &str = "Could not start the local Google sign-in callback.";
const DENIED: &str =
    "Google sign-in denied. Allow the selected services or select fewer permissions.";

#[derive(Deserialize)]
struct Config {
    installed: Desktop,
}
#[derive(Deserialize, Serialize)]
struct Desktop {
    client_id: String,
    client_secret: String,
}

#[derive(Deserialize, Serialize)]
pub struct Account {
    client: Desktop,
    refresh_token: String,
    pub access: Access,
}

#[derive(Deserialize)]
struct Token {
    access_token: String,
    refresh_token: Option<String>,
    scope: Option<String>,
}

impl Access {
    fn scope(self) -> Result<String> {
        if self.modify && !self.gmail {
            return Err("Select Gmail before enabling changes.");
        }
        let scope = if self.modify { MODIFY } else { GMAIL };
        match (self.gmail, self.calendar) {
            (true, true) => Ok(format!("{scope} {CALENDAR}")),
            (true, false) => Ok(scope.into()),
            (false, true) => Ok(CALENDAR.into()),
            _ => Err("Select at least one Google service."),
        }
    }
    fn check(self, granted: &str) -> Result<()> {
        let expected = self.scope()?;
        let has = |list: &str, item: &str| list.split_ascii_whitespace().any(|s| s == item);
        if expected.split_ascii_whitespace().all(|s| has(granted, s))
            && granted.split_ascii_whitespace().all(|s| has(&expected, s))
        {
            Ok(())
        } else {
            Err(DENIED)
        }
    }
}

impl Desktop {
    fn parse(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > 32768 {
            return Err(FILE);
        }
        let config: Config = serde_json::from_slice(bytes).map_err(|_| FILE)?;
        let value = config.installed;
        let id = value
            .client_id
            .strip_suffix(".apps.googleusercontent.com")
            .ok_or(FILE)?;
        if id.is_empty()
            || id.len() > 256
            || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            || value.client_secret.is_empty()
            || value.client_secret.len() > 512
        {
            return Err(FILE);
        }
        Ok(value)
    }
    fn token(&self, http: &Client, grant: &[(&str, &str)]) -> RequestBuilder {
        let mut form = vec![
            ("client_id", self.client_id.as_str()),
            ("client_secret", self.client_secret.as_str()),
        ];
        form.extend_from_slice(grant);
        http.post(TOKEN).form(&form)
    }
}

impl Account {
    pub(super) async fn bearer(&self, client: &Client) -> Result<String> {
        let token: Token = request(
            self.client.token(
                client,
                &[
                    ("grant_type", "refresh_token"),
                    ("refresh_token", self.refresh_token.as_str()),
                ],
            ),
            16384,
        )
        .await?;
        if let Some(scope) = token.scope {
            self.access.check(&scope)?;
        }
        if token.access_token.is_empty() {
            return Err(AUTH);
        }
        Ok(token.access_token)
    }
}

fn random() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| LOOPBACK)?;
    Ok(B64.encode(bytes))
}

fn login(
    client: &Desktop,
    access: Access,
    redirect: &str,
    state: &str,
    verifier: &str,
) -> Result<Url> {
    let mut url = Url::parse("https://accounts.google.com/o/oauth2/v2/auth").map_err(|_| FILE)?;
    url.query_pairs_mut().extend_pairs([
        ("client_id", client.client_id.as_str()),
        ("redirect_uri", redirect),
        ("response_type", "code"),
        ("scope", &access.scope()?),
        ("access_type", "offline"),
        ("prompt", "consent select_account"),
        ("state", state),
        (
            "code_challenge",
            &B64.encode(Sha256::digest(verifier.as_bytes())),
        ),
        ("code_challenge_method", "S256"),
    ]);
    Ok(url)
}

fn callback(header: &str, host: &str, state: &str) -> Option<Result<String>> {
    let mut lines = header.split("\r\n");
    let path = lines
        .next()?
        .strip_prefix("GET /?")?
        .strip_suffix(" HTTP/1.1")?;
    let mut hosts = lines.filter_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("host").then(|| value.trim())
    });
    if hosts.next()? != host || hosts.next().is_some() || path.contains([' ', '#']) {
        return None;
    }
    let url = Url::parse(&format!("http://{host}/?{path}")).ok()?;
    let (mut seen, mut code, mut denied) = (false, None, false);
    for (key, value) in url.query_pairs() {
        match key.as_ref() {
            "state" if seen || value != state => return None,
            "state" => seen = true,
            "code" if code.is_some() || value.is_empty() => return None,
            "code" => code = Some(value.into_owned()),
            "error" => denied = true,
            _ => (),
        }
    }
    if !seen {
        None
    } else if denied {
        Some(Err(DENIED))
    } else {
        code.map(Ok)
    }
}

async fn receive(mut stream: TcpStream, host: &str, state: &str) -> Option<Result<String>> {
    let mut bytes = [0; 8192];
    let mut n = 0;
    let result = loop {
        let size = stream.read(&mut bytes[n..]).await.ok()?;
        if size == 0 {
            return None;
        }
        n += size;
        if let Some(end) = bytes[..n].windows(4).position(|v| v == b"\r\n\r\n") {
            break callback(std::str::from_utf8(&bytes[..end]).ok()?, host, state);
        }
    };
    let status = if result.is_some() {
        "200 OK"
    } else {
        "400 Bad Request"
    };
    let reply = format!("HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'\r\nConnection: close\r\n\r\nReturn to SAN AI to check sign-in. You can close this tab.");
    let _ = stream.write_all(reply.as_bytes()).await;
    result
}

async fn wait(listener: TcpListener, host: &str, state: &str) -> Result<String> {
    loop {
        let (stream, _) = listener.accept().await.map_err(|_| LOOPBACK)?;
        if let Ok(Some(result)) =
            timeout(Duration::from_secs(2), receive(stream, host, state)).await
        {
            return result;
        }
    }
}

pub async fn authorize(
    bytes: &[u8],
    access: Access,
    open: impl FnOnce(&str) -> bool,
) -> Result<Account> {
    let client = Desktop::parse(bytes)?;
    let (state, verifier) = (random()?, random()?);
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|_| LOOPBACK)?;
    let host = listener.local_addr().map_err(|_| LOOPBACK)?.to_string();
    let redirect = format!("http://{host}/");
    let url = login(&client, access, &redirect, &state, &verifier)?;
    if !open(url.as_str()) {
        return Err("Could not open your default browser.");
    }
    let code = timeout(Duration::from_secs(180), wait(listener, &host, &state))
        .await
        .map_err(|_| "Sign-in timed out. Try again.")??;
    let token: Token = request(
        client.token(
            &http()?,
            &[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("code_verifier", &verifier),
                ("redirect_uri", &redirect),
            ],
        ),
        16384,
    )
    .await?;
    access.check(token.scope.as_deref().ok_or(DENIED)?)?;
    let refresh_token = token.refresh_token.filter(|t| !t.is_empty()).ok_or(AUTH)?;
    Ok(Account {
        client,
        refresh_token,
        access,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const BOTH: Access = Access {
        gmail: true,
        modify: false,
        calendar: true,
    };

    #[test]
    fn desktop_client_pkce_and_form() {
        let bytes = br#"{"installed":{"client_id":"123-example.apps.googleusercontent.com","client_secret":"fixture","token_uri":"https://example.org/"}}"#;
        let app = Desktop::parse(bytes).unwrap();
        assert!(Desktop::parse(br#"{"web":{}}"#).is_err());
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let url = login(&app, BOTH, "http://127.0.0.1:1234/", "sample", verifier).unwrap();
        assert_eq!(url.host_str(), Some("accounts.google.com"));
        assert!(url
            .as_str()
            .contains("code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"));
        assert!(!url.as_str().contains("fixture") && !url.as_str().contains(verifier));
        let req = app
            .token(&http().unwrap(), &[("code", "x+y")])
            .build()
            .unwrap();
        assert_eq!(req.url().as_str(), TOKEN);
        let body = std::str::from_utf8(req.body().unwrap().as_bytes().unwrap()).unwrap();
        assert!(
            body.contains("client_id=123-")
                && body.contains("client_secret=fixture")
                && body.contains("code=x%2By")
        );
        assert_ne!(random().unwrap(), random().unwrap());
    }

    #[test]
    fn scopes_are_explicit() {
        assert!(BOTH.check(GMAIL).is_err());
        assert!(BOTH.check(&format!("{MODIFY} {CALENDAR}")).is_err());
        assert!(Access {
            modify: true,
            ..BOTH
        }
        .check(&format!("{MODIFY} {CALENDAR}"))
        .is_ok());
        assert!(BOTH.check(&format!("{GMAIL} {CALENDAR} extra")).is_err());
        assert!(BOTH.check(&format!("{CALENDAR} {GMAIL}")).is_ok());
        assert!(Access {
            gmail: false,
            modify: false,
            calendar: false
        }
        .scope()
        .is_err());
        assert_eq!(
            Access {
                gmail: true,
                modify: false,
                calendar: false
            }
            .scope()
            .unwrap(),
            GMAIL
        );
    }

    #[tokio::test]
    async fn loopback_rejects_wrong_host_or_state_and_never_echoes_code() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let run = async {
            for (query, authority) in [
                ("state=a&code=x", "other"),
                ("state=b&code=x", &host),
                ("state=a&state=a&code=x", &host),
                ("state=a&code=private%2Bcode", &host),
            ] {
                let mut stream = TcpStream::connect(&host).await.unwrap();
                stream
                    .write_all(
                        format!("GET /?{query} HTTP/1.1\r\nHost: {authority}\r\n\r\n").as_bytes(),
                    )
                    .await
                    .unwrap();
                let mut reply = String::new();
                stream.read_to_string(&mut reply).await.unwrap();
                assert!(!reply.contains("private"));
            }
        };
        let (code, _) = tokio::join!(
            timeout(Duration::from_secs(3), wait(listener, &host, "a")),
            run
        );
        assert_eq!(code.unwrap().unwrap(), "private+code");
        assert_eq!(
            callback(
                "GET /?state=a&error=denied HTTP/1.1\r\nHost: local",
                "local",
                "a"
            ),
            Some(Err(DENIED))
        );
    }
}
