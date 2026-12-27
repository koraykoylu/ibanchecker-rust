# ibanchecker

Official Rust client for the [ibanchecker.cash](https://ibanchecker.cash) IBAN validation API.

Validate IBANs across 92 countries, one at a time or up to 10,000 in one request, see what to read before you pay an account, extract IBANs from free text, look up country format specifications, resolve SWIFT/BIC codes, and draw payment QR codes. No IBAN data is stored or logged; all validation runs in memory at the edge.

[![crates.io](https://img.shields.io/crates/v/ibanchecker.svg)](https://crates.io/crates/ibanchecker)
[![docs.rs](https://docs.rs/ibanchecker/badge.svg)](https://docs.rs/ibanchecker)

## Install

```bash
cargo add ibanchecker
```

Requires Rust 1.88 or newer. The client is async and built on `reqwest` with `rustls`, so it needs no system OpenSSL.

## Quick start

```rust
use ibanchecker::Client;

#[tokio::main]
async fn main() -> Result<(), ibanchecker::Error> {
    // Every method except country_format needs an API key; a free one covers
    // validate, 100 requests a month: https://ibanchecker.cash/api-docs
    let api_key = std::env::var("IBANCHECKER_API_KEY").expect("set IBANCHECKER_API_KEY");
    let client = Client::with_api_key(api_key);

    let result = client.validate("DE89 3704 0044 0532 0130 00").await?;

    if result.valid {
        println!("{}", result.country_name); // Germany
        println!("{}", result.bank_name);    // Commerzbank AG Cologne
        println!("{}", result.bic);          // COBADEFFXXX
    } else {
        println!("{} ({})", result.error, result.error_code);
    }

    Ok(())
}
```

## Authentication

Every method except `country_format` needs an API key, and that includes `lookup_bic`, which used to work without one. Without a key the API answers HTTP 401 and the client returns `Error::Authentication`. Request a free key at [ibanchecker.cash/api-docs](https://ibanchecker.cash/api-docs); it arrives by email in seconds. Paid plans with higher quotas are at [ibanchecker.cash/pricing](https://ibanchecker.cash/pricing).

What a key can call follows its plan:

- A free key covers `validate` only, 100 requests a month.
- `validate_bulk`, `lookup_bic` and `payment_qr` need the Basic plan or above (Basic, Starter, Growth, Enterprise).
- One bulk call takes 500 IBANs on Basic, 2,500 on Starter and 10,000 on Growth and Enterprise.
- `payment_check` on a result is filled from the Basic plan, `schemes` from the Starter plan.
- `extract` needs the Growth plan or above (Growth, Enterprise).

A call outside the key's plan gets HTTP 403 with code `PLAN_REQUIRED`, which the client returns as `Error::Api` (see [Error handling](#error-handling)).

A key whose email address has a verified account at [ibanchecker.cash/dashboard](https://ibanchecker.cash/dashboard) can try the methods its plan lacks: `validate_bulk` with up to 10 IBANs per call, `lookup_bic`, `payment_qr`, and `extract` with up to 5,000 characters per call (50,000 on a plan that includes it). The trial applies to any plan that lacks the method, so a Basic key with a verified account can try `extract`. A call over the size the plan or the trial takes gets HTTP 400 (`Error::BadRequest`) with code `TOO_MANY_IBANS` for `validate_bulk` or `TEXT_TOO_LONG` for `extract`.

`country_format` works without a key. It is limited to 100 requests an hour per IP, with or without one; beyond that the API answers HTTP 429 with code `RATE_LIMIT_EXCEEDED`. This hourly limit applies only to country formats.

```rust
let client = Client::with_api_key("YOUR_API_KEY");

let client = Client::builder()
    .api_key(std::env::var("IBANCHECKER_API_KEY").unwrap_or_default())
    .timeout(std::time::Duration::from_secs(3))
    .build()?;

// Country formats only: no key needed.
let client = Client::new();
```

The key is sent as `Authorization: Bearer <key>`.

### How requests are counted

`validate`, `lookup_bic` and `payment_qr` count one request per call. `validate_bulk` counts one request per IBAN, and `extract` one per IBAN found, with at least one per call. A call that costs more than the requests left this month gets HTTP 429 with code `QUOTA_EXCEEDED` (`Error::RateLimit`), so a bulk call of 50 IBANs with 20 requests left gets 429. The monthly quota is shared by all keys of the same email address.

## Methods

| Method | API key | Description |
| --- | --- | --- |
| `validate(iban)` | required, any plan | Validate a single IBAN. Returns a `ValidationResult`. |
| `validate_bulk(ibans)` | required, Basic or above | Validate a list: 500 IBANs on Basic, 2,500 on Starter, 10,000 on Growth and Enterprise (10 on a trial). Returns a `BatchResult`. |
| `validate_bulk_idempotent(ibans, key)` | required, Basic or above | The same with an idempotency key, so a retry is not charged twice. |
| `extract(text)` | required, Growth or above | Find and validate IBANs in free text (up to 50,000 chars; 5,000 on a trial). Returns a `BatchResult`. |
| `country_format(country)` | not needed | IBAN format spec for an ISO country code. Returns a `FormatSpec`. |
| `lookup_bic(bic)` | required, Basic or above | Resolve an 8 or 11 character BIC. Returns a `BankRecord`. |
| `payment_qr(&code)` | required, Basic or above | Draw the EPC payment QR code for a SEPA account. Returns the image as `Vec<u8>`. |

A key whose plan lacks `validate_bulk`, `extract`, `lookup_bic` or `payment_qr` can still try it when the key's email address has a verified account; see [Authentication](#authentication).

### Bulk validation

```rust
let batch = client
    .validate_bulk(["DE89370400440532013000", "GB29NWBK60161331926819", "XX00"])
    .await?;

println!("{} of {} valid", batch.valid_count, batch.count);

for result in &batch.results { // results come back in input order
    println!("{} {}", result.iban, result.valid);
}
```

A call that timed out may still have been charged. Send an idempotency key with it, and the same key with the same list is answered again within 24 hours without using more requests. The key is 16 to 128 visible ASCII characters, a UUID for example. The default timeout is 10 seconds; give the client a longer one for a list of thousands.

```rust
let client = Client::builder()
    .api_key(api_key)
    .timeout(std::time::Duration::from_secs(60))
    .build()?;

let key = uuid::Uuid::new_v4().to_string(); // keep it with the list until you have the answer
let batch = client.validate_bulk_idempotent(&ibans, &key).await?;
```

### Payment check

`result.payment_check` holds what to read before you pay a valid IBAN: `bank_status` (`"active"`, `"merged"`, `"closed"`, or empty when no bank is held for the code), `bank_code_withdrawn`, and `warnings`. A warning has a `code` (`BANK_MERGED`, `BANK_CLOSED`, `BANK_CODE_WITHDRAWN`, `BANK_NOTICE`, `SORT_CODE_MISMATCH`, `NATIONAL_CHECK_FAILED`), a `message`, and, where one is held, the bank's `successor` and the `source` of the notice.

None of it changes `valid`, and it does not say whether the account exists or whose it is. It comes with the Basic plan and above; below it, on trial calls and on an invalid IBAN it is `None`.

```rust
let result = client.validate("ES0200750418150200051332").await?;

if let Some(check) = &result.payment_check {
    for w in &check.warnings {
        println!("{} {}", w.code, w.message);     // BANK_MERGED Banco Popular was absorbed by ...
        println!("{} {}", w.successor, w.source); // Banco Santander https://www.santander.com/...
    }
}
```

### Payment schemes

`result.schemes` tells whether the bank takes part in SEPA Credit Transfer (`sct`), SEPA Instant (`sct_inst`), the two direct debit schemes (`sdd_core`, `sdd_b2b`) and Verification of Payee (`vop`), as the EPC registers stand on the day of the call. Each is an `Option<bool>`, `None` when it is not known; all five are `None` for a bank that has closed or merged.

It comes with the Starter plan and above; below it, on trial calls and when the bank is not in the directory it is `None`. `lookup_bic` returns the same `schemes` from the Basic plan.

```rust
if result.schemes.as_ref().and_then(|s| s.sct_inst) == Some(true) {
    println!("The bank takes instant payments");
}
```

### Payment QR code

`payment_qr` draws the EPC payment QR code, also called GiroCode, that banking apps read to fill in a SEPA transfer. It returns the image itself, an SVG or a PNG.

```rust
use ibanchecker::{PaymentQr, QrFormat};

let code = PaymentQr::new("DE89370400440532013000", "Example GmbH") // the beneficiary
    .amount("49.90") // euros
    .reference("Invoice 2026-118")
    .format(QrFormat::Png) // Svg by default
    .size(512); // pixels, 128 to 2048

let png = client.payment_qr(&code).await?;
std::fs::write("invoice.png", png)?;
```

A code carries `reference` (free text) or `structured_reference` (ISO 11649, `RF...`), not both. `bic`, `purpose` and `info` are optional. A field that cannot go into the code returns `Error::BadRequest` with code `INVALID_QR_FIELD` and its name in the body's `field`, and uses no request. Nothing is stored.

### Extract from text

```rust
let batch = client
    .extract("Please wire to DE89 3704 0044 0532 0130 00 by Friday.")
    .await?;

for result in &batch.results {
    println!("{} {}", result.iban, result.bank_name);
}
```

### Country format and BIC lookup

```rust
let spec = client.country_format("DE").await?;
println!("{} {}", spec.length, spec.example); // 22 DE89370400440532013000

for field in &spec.bban_fields {
    println!("{} ({})", field.label, field.length); // BLZ (8), Account No. (10)
}

// Needs a key on the Basic plan or above, or a verified account to try it.
let bank = client.lookup_bic("DEUTDEFF").await?;
println!("{} {}", bank.bank_name, bank.city); // Deutsche Bank AG Frankfurt  FRANKFURT AM MAIN
```

### Tri-state fields are `Option<bool>`

`national_check_valid`, `sepa` and `swift` are `Option<bool>`. The API distinguishes false from absent, so `None` means "not known for this IBAN" rather than "no".

```rust
let result = client.validate("DE84100100100532013000").await?;

if result.valid && result.national_check_valid == Some(false) {
    println!("Valid IBAN, but the account number looks mistyped.");
}
```

`national_check_valid` reports a domestic account check digit run on top of the ISO 13616 checksum, such as Germany's per-bank Prüfziffer or the UK sort-code and account modulus check. It is advisory: an IBAN with `valid` true is a valid IBAN whatever this says.

### Bank logo

`result.bank_logo` and `bank.bank_logo` are an `Option<BankLogo>`. It carries the mark the ibanchecker.cash result card shows: a file for light backgrounds, a file for dark backgrounds (the same URL when one file reads on both), whether the dark file needs a light chip behind it, and the format (`svg`, `png` or `webp`). Logos come with the Basic plan and above: on the Free plan, trial calls included, the field is always `None`. On a paid plan it is `None` when no verified logo is held for the bank (every logo is checked by hand against the bank's current mark, so not every bank has one yet) or when the bank code belongs to an institution other than the BIC's holder. The logos are the banks' trademarks, provided to identify the bank.

```rust
if let Some(logo) = &result.bank_logo {
    println!("{} {} {} {}", logo.on_light, logo.on_dark, logo.dark_needs_light_backing, logo.format);
}
```

## Error handling

A malformed IBAN is **not** an error: `validate` returns a `ValidationResult` with `valid` false. `Error` is returned when the API refuses the request (400, an empty IBAN included), the key (401) or the plan (403), when a country code or BIC is not found (404), when a limit is reached (429), and on server-side or transport problems.

```rust
use ibanchecker::Error;

match client.lookup_bic("ZZZZZZZZ").await {
    Ok(bank) => println!("{}", bank.bank_name),
    Err(Error::NotFound(_)) => println!("No bank for that BIC"),
    Err(Error::Authentication(_)) => println!("Check your API key"),
    Err(Error::Api(api)) if api.code == "PLAN_REQUIRED" => println!("Not on this plan: {}", api.message),
    Err(Error::RateLimit(api)) => println!("Out of requests: {}", api.message),
    Err(e) => println!("{e}"),
}
```

| Variant | Returned when |
| --- | --- |
| `Error::BadRequest` | HTTP 400, the request was malformed (`INVALID_QR_FIELD`, `INVALID_IDEMPOTENCY_KEY` among others), or over the size the plan or the trial takes (`TOO_MANY_IBANS`, `TEXT_TOO_LONG`) |
| `Error::Authentication` | HTTP 401, the API key is missing, invalid or inactive; every method except `country_format` needs one |
| `Error::NotFound` | HTTP 404, no such country code or BIC |
| `Error::RateLimit` | HTTP 429: `QUOTA_EXCEEDED` when a call costs more than the requests left this month in the quota shared by all keys of the same email address, `RATE_LIMIT_EXCEEDED` when `country_format` calls, with or without a key, pass 100 an hour per IP |
| `Error::Api` | HTTP 403 `PLAN_REQUIRED` when the key's plan does not include the method; any other error status, or a body that could not be read |
| `Error::Transport` | the request never reached the API: DNS, TLS, connection, timeout |

Every variant except `Transport` carries an `ApiError` with the status, the machine-readable code and the decoded body, reachable through `Error::api()`, `Error::status()` and `Error::code()`.

The client has no variant of its own for HTTP 403: a `PLAN_REQUIRED` answer arrives as `Error::Api` with `status` 403 and `code` `"PLAN_REQUIRED"`. Its body carries `required_plan` (`"basic"` or `"growth"`) and `upgrade_url`:

```rust
if let Err(Error::Api(api)) = client.extract("Please wire to DE89 3704 0044 0532 0130 00").await {
    if api.code == "PLAN_REQUIRED" {
        let body = api.body.unwrap_or_default();
        println!("Needs the {} plan", body["required_plan"].as_str().unwrap_or_default());
        println!("Upgrade: {}", body["upgrade_url"].as_str().unwrap_or_default());
    }
}
```

A `QUOTA_EXCEEDED` body also carries `retry_after`, the seconds until the quota resets on the 1st of next month (UTC), and `upgrade_url`:

```rust
if let Err(Error::RateLimit(api)) = client.validate("DE89370400440532013000").await {
    if api.code == "QUOTA_EXCEEDED" {
        let body = api.body.unwrap_or_default();
        println!("Monthly quota used, resets in {} seconds", body["retry_after"]);
        println!("Upgrade: {}", body["upgrade_url"].as_str().unwrap_or_default());
    }
}
```

## Your own HTTP client

```rust
let client = Client::builder()
    .http_client(my_reqwest_client)
    .build()?;
```

That replaces the timeout and the redirect policy below, so set both on the client you pass in.

### Redirects are refused, not followed

The default client stops at a redirect and returns an error naming the target. That is deliberate, for two reasons. `reqwest` turns a POST into a GET on a 301, as the RFC asks, so an `http://` base URL would reach the https endpoint as a GET and come back `405 Method Not Allowed` with nothing to explain it. And a redirect to another host is how an API key travels somewhere it was never meant to go.

Use an `https` base URL and the situation does not arise.

## Raw responses

Every model keeps the untouched response body in `raw`, so a field added to the API later is reachable without waiting for a client release.

```rust
let result = client.validate("DE89370400440532013000").await?;
println!("{}", result.raw["transfer_type"]); // "SEPA+SWIFT"
```

## Tests

```bash
cargo test
```

The suite runs against `wiremock`, so it needs no network.

## Links

- Website: https://ibanchecker.cash
- API documentation: https://ibanchecker.cash/api-docs
- OpenAPI spec: https://ibanchecker.cash/openapi.json
- Free online tools: https://ibanchecker.cash/tools

Clients for other languages: [Python](https://pypi.org/project/ibanchecker/), [PHP](https://packagist.org/packages/ibanchecker/client), [JavaScript](https://www.npmjs.com/package/@ibanchecker/client), [Ruby](https://rubygems.org/gems/ibanchecker), [Go](https://pkg.go.dev/github.com/koraykoylu/ibanchecker-go), and an [MCP server](https://www.npmjs.com/package/@ibanchecker/mcp).

## License

MIT
