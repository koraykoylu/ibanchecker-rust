use std::time::Duration;

use reqwest::{header, Method};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use crate::{BankRecord, BatchResult, Error, FormatSpec, PaymentQr, Result, ValidationResult};

/// The version that goes out in the `User-Agent` header.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The production API.
pub const DEFAULT_BASE_URL: &str = "https://ibanchecker.cash/api/v1";

const JSON: &str = "application/json";

/// Client for the ibanchecker.cash API.
///
/// Cloning is cheap: the inner HTTP client shares its connection pool.
#[derive(Debug, Clone)]
pub struct Client {
    api_key: Option<String>,
    base_url: String,
    http: reqwest::Client,
}

/// Builds a [`Client`].
#[derive(Debug, Default)]
pub struct ClientBuilder {
    api_key: Option<String>,
    base_url: Option<String>,
    timeout: Option<Duration>,
    http: Option<reqwest::Client>,
}

impl ClientBuilder {
    /// Sets the API key. Every method except [`Client::country_format`] needs
    /// one, and what a key can call follows its plan (see the crate docs).
    /// [`Client::country_format`] works without it; it is limited to 100
    /// requests an hour per IP, with or without a key. An empty key counts as
    /// no key.
    pub fn api_key(mut self, key: impl Into<String>) -> Self {
        let key = key.into();
        self.api_key = if key.is_empty() { None } else { Some(key) };
        self
    }

    /// Points the client at a different host. Any trailing slash is trimmed.
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = Some(url.into().trim_end_matches('/').to_string());
        self
    }

    /// Sets the request timeout. Ignored when [`ClientBuilder::http_client`]
    /// supplies a client of its own.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Routes the calls through an application's own HTTP client. It replaces
    /// the timeout and the redirect policy below, so set both on the client
    /// passed in.
    pub fn http_client(mut self, http: reqwest::Client) -> Self {
        self.http = Some(http);
        self
    }

    /// Builds the client.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Transport`] when the underlying HTTP client cannot be
    /// constructed, which in practice means a TLS backend that failed to load.
    pub fn build(self) -> Result<Client> {
        let http = match self.http {
            Some(http) => http,
            None => reqwest::Client::builder()
                .timeout(self.timeout.unwrap_or(Duration::from_secs(10)))
                // Refusing beats following. reqwest, like net/http, turns a
                // POST into a GET on a 301, as the RFC asks, so an http base
                // URL would reach the https endpoint as a GET and come back
                // 405 Method Not Allowed with nothing to explain it. And a
                // redirect to another host is how an API key travels somewhere
                // it was never meant to go.
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
        };

        Ok(Client {
            api_key: self.api_key,
            base_url: self
                .base_url
                .unwrap_or_else(|| DEFAULT_BASE_URL.to_string()),
            http,
        })
    }
}

impl Client {
    /// A client with no API key, pointed at production.
    ///
    /// Enough for [`Client::country_format`] only. Every other method,
    /// [`Client::lookup_bic`] included, needs a key: use
    /// [`Client::with_api_key`].
    ///
    /// # Panics
    ///
    /// Panics if the HTTP client cannot be built. Use
    /// [`Client::builder`] when that should be handled instead.
    pub fn new() -> Self {
        Self::builder().build().expect("default HTTP client")
    }

    /// A client with an API key, pointed at production.
    ///
    /// # Panics
    ///
    /// Panics if the HTTP client cannot be built.
    pub fn with_api_key(key: impl Into<String>) -> Self {
        Self::builder()
            .api_key(key)
            .build()
            .expect("default HTTP client")
    }

    /// Starts building a client.
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    /// Validates a single IBAN.
    ///
    /// A malformed IBAN is not an error: the result comes back with `valid`
    /// false and an `error` plus `error_code` explaining why.
    ///
    /// Needs an API key; a free key covers it. Without one this returns
    /// [`Error::Authentication`]. Counts one request.
    pub async fn validate(&self, iban: &str) -> Result<ValidationResult> {
        self.request(Method::POST, "/validate", Some(json!({ "iban": iban })))
            .await
    }

    /// Validates a list of IBANs in one request. Results come back in the same
    /// order as the input.
    ///
    /// One call takes 500 IBANs on the Basic plan, 2,500 on Starter and 10,000 on
    /// Growth and Enterprise. Without a key this returns
    /// [`Error::Authentication`]; with a key whose plan lacks it, [`Error::Api`]
    /// with status 403 and code `PLAN_REQUIRED`. A key whose email address has
    /// a verified account at <https://ibanchecker.cash/dashboard> can try it
    /// with up to 10 IBANs per call. A longer list than the plan or the trial
    /// takes returns [`Error::BadRequest`] with code `TOO_MANY_IBANS`.
    ///
    /// Counts one request per IBAN.
    pub async fn validate_bulk<I, S>(&self, ibans: I) -> Result<BatchResult>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.bulk(ibans, None).await
    }

    /// [`Client::validate_bulk`] with an idempotency key, which makes a retry
    /// safe: the same key with the same list is answered again within 24 hours
    /// without using more requests.
    ///
    /// The key is 16 to 128 visible ASCII characters, a UUID for example. One of
    /// another shape returns [`Error::BadRequest`] with code
    /// `INVALID_IDEMPOTENCY_KEY`.
    pub async fn validate_bulk_idempotent<I, S>(
        &self,
        ibans: I,
        idempotency_key: &str,
    ) -> Result<BatchResult>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.bulk(ibans, Some(idempotency_key)).await
    }

    async fn bulk<I, S>(&self, ibans: I, idempotency_key: Option<&str>) -> Result<BatchResult>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let list: Vec<String> = ibans.into_iter().map(|s| s.as_ref().to_string()).collect();
        let mut req = self
            .builder_for(Method::POST, "/validate/bulk", JSON)
            .json(&json!({ "ibans": list }));
        if let Some(key) = idempotency_key {
            req = req.header("Idempotency-Key", key);
        }
        Self::decode(Self::send(req).await?)
    }

    /// Draws the EPC payment QR code (GiroCode) for a SEPA account and returns
    /// the bytes of the image, an SVG or a PNG.
    ///
    /// Needs an API key on the Basic plan or above, or a key with a verified
    /// account on the trial. Counts one request; a refused field returns
    /// [`Error::BadRequest`] with code `INVALID_QR_FIELD` and counts none.
    /// Nothing is stored.
    pub async fn payment_qr(&self, code: &PaymentQr) -> Result<Vec<u8>> {
        let accept = "image/svg+xml, image/png, application/json";
        let req = self.builder_for(Method::POST, "/qr", accept).json(code);
        Ok(Self::send(req).await?.1)
    }

    /// Scans free text (emails, invoices) for IBAN-shaped strings and
    /// validates each candidate. Up to 50,000 characters per request.
    ///
    /// Needs an API key on the Growth plan or above. Without a key this returns
    /// [`Error::Authentication`]; with a key whose plan lacks it, [`Error::Api`]
    /// with status 403 and code `PLAN_REQUIRED`. A key whose email address has
    /// a verified account at <https://ibanchecker.cash/dashboard> can try it
    /// with up to 5,000 characters per call; a trial call over that returns
    /// [`Error::BadRequest`] with code `TEXT_TOO_LONG`.
    ///
    /// Counts one request per IBAN found, at least one per call.
    pub async fn extract(&self, text: &str) -> Result<BatchResult> {
        self.request(Method::POST, "/extract", Some(json!({ "text": text })))
            .await
    }

    /// The IBAN format specification for an ISO 3166-1 alpha-2 country code,
    /// for example `"DE"`.
    ///
    /// Works without an API key. Limited to 100 requests an hour per IP, with
    /// or without one; past that this returns [`Error::RateLimit`] with code
    /// `RATE_LIMIT_EXCEEDED`.
    pub async fn country_format(&self, country: &str) -> Result<FormatSpec> {
        let path = format!("/formats/{}", escape(&country.to_lowercase()));
        self.request(Method::GET, &path, None).await
    }

    /// Resolves an 8 or 11 character ISO 9362 BIC to a bank record.
    ///
    /// Needs an API key on the Basic plan or above. Without a key this returns
    /// [`Error::Authentication`]; with a key whose plan lacks it, [`Error::Api`]
    /// with status 403 and code `PLAN_REQUIRED`. A key whose email address has
    /// a verified account at <https://ibanchecker.cash/dashboard> can try it.
    ///
    /// Counts one request.
    pub async fn lookup_bic(&self, bic: &str) -> Result<BankRecord> {
        let path = format!("/swift/{}", escape(&bic.to_uppercase()));
        self.request(Method::GET, &path, None).await
    }

    async fn request<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        payload: Option<Value>,
    ) -> Result<T> {
        let mut req = self.builder_for(method, path, JSON);
        if let Some(body) = payload {
            req = req.json(&body);
        }
        Self::decode(Self::send(req).await?)
    }

    fn builder_for(&self, method: Method, path: &str, accept: &str) -> reqwest::RequestBuilder {
        let req = self
            .http
            .request(method, format!("{}{}", self.base_url, path))
            .header(header::ACCEPT, accept)
            .header(header::USER_AGENT, format!("ibanchecker-rust/{VERSION}"));

        match &self.api_key {
            Some(key) => req.header(header::AUTHORIZATION, format!("Bearer {key}")),
            None => req,
        }
    }

    /// Returns the status and the untouched body of a successful answer.
    async fn send(req: reqwest::RequestBuilder) -> Result<(u16, Vec<u8>)> {
        let response = req.send().await?;
        let status = response.status();

        // Read before the body is consumed: under Policy::none the redirect
        // response is handed back as-is, and its Location is the only thing
        // that can name where the base URL actually points.
        let location = response
            .headers()
            .get(header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);

        let body = response.bytes().await?.to_vec();

        if status.is_redirection() {
            return Err(Error::unreadable(
                status.as_u16(),
                &format!(
                    "refusing to follow the redirect to {}: set the base URL to that address \
                     (the API is https, and an http base URL redirects)",
                    location.as_deref().unwrap_or("another address")
                ),
            ));
        }

        if status.is_client_error() || status.is_server_error() {
            return Err(Error::from_status(
                status.as_u16(),
                serde_json::from_slice(&body).ok(),
            ));
        }

        Ok((status.as_u16(), body))
    }

    fn decode<T: DeserializeOwned>((status, body): (u16, Vec<u8>)) -> Result<T> {
        if body.trim_ascii().is_empty() {
            return Err(Error::unreadable(status, "the API returned an empty body"));
        }
        let value: Value = serde_json::from_slice(&body)
            .map_err(|_| Error::unreadable(status, "the API returned a body that is not JSON"))?;
        serde_json::from_value(value)
            .map_err(|e| Error::unreadable(status, &format!("could not decode the response: {e}")))
    }
}

impl Default for Client {
    fn default() -> Self {
        Self::new()
    }
}

/// Percent-encodes everything outside the unreserved set of RFC 3986, so a
/// value cannot climb out of its path segment.
fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}
