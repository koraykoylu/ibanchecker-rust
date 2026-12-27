//! Official Rust client for the [ibanchecker.cash](https://ibanchecker.cash)
//! IBAN validation API.
//!
//! Validate IBANs across 92 countries, one at a time or up to 10,000 in one
//! request, extract IBANs from free text, look up country format
//! specifications, resolve SWIFT/BIC codes and draw payment QR codes.
//!
//! Every method except [`Client::country_format`] needs an API key, including
//! [`Client::lookup_bic`]; without one the API answers 401 and the call returns
//! [`Error::Authentication`]. A free key arrives by email in seconds: request
//! it at <https://ibanchecker.cash/api-docs>. Paid plans are at
//! <https://ibanchecker.cash/pricing>.
//!
//! What a key can call follows its plan. A free key covers
//! [`Client::validate`] only, 100 requests a month. [`Client::validate_bulk`],
//! [`Client::lookup_bic`] and [`Client::payment_qr`] need the Basic plan or
//! above, and [`Client::extract`] the Growth plan or above. A call outside the key's plan
//! returns [`Error::Api`] with status 403 and code `PLAN_REQUIRED`. A key whose
//! email address has a verified account at <https://ibanchecker.cash/dashboard>
//! can try the methods its plan lacks, with smaller limits per call.
//!
//! [`Client::validate`], [`Client::lookup_bic`] and [`Client::payment_qr`] count
//! one request per call.
//! [`Client::validate_bulk`] counts one request per IBAN and
//! [`Client::extract`] one per IBAN found (at least one per call). The monthly
//! quota is shared by all keys of the same email address.
//! [`Client::country_format`] works without a key; it is limited to 100
//! requests an hour per IP, with or without one.
//!
//! ```no_run
//! # async fn run() -> Result<(), ibanchecker::Error> {
//! let api_key = std::env::var("IBANCHECKER_API_KEY").expect("set IBANCHECKER_API_KEY");
//! let client = ibanchecker::Client::with_api_key(api_key);
//!
//! let result = client.validate("DE89 3704 0044 0532 0130 00").await?;
//! if result.valid {
//!     println!("{} {}", result.bank_name, result.bic);
//! } else {
//!     println!("{} ({})", result.error, result.error_code);
//! }
//! # Ok(())
//! # }
//! ```
//!
//! A malformed IBAN is not an error: [`Client::validate`] returns a
//! [`ValidationResult`] with `valid` false and an `error` plus `error_code`
//! explaining why. [`Error`] is returned for bad requests (HTTP 400, an empty
//! IBAN included), unknown country codes and BICs (404), and authentication,
//! plan, quota, rate-limit, server-side and transport problems.
//!
//! # Tri-state fields
//!
//! `national_check_valid`, `sepa`, `swift` and the scheme flags are
//! `Option<bool>`. The API distinguishes false from absent, so `None` means "not
//! known" rather than "no".
//!
//! # Raw responses
//!
//! Every model keeps the untouched response body in `raw`, so a field added to
//! the API later is reachable without waiting for a client release.

#![forbid(unsafe_code)]
#![warn(missing_docs, missing_debug_implementations)]

mod client;
mod error;
mod models;
mod payment_qr;

pub use client::{Client, ClientBuilder, DEFAULT_BASE_URL, VERSION};
pub use error::{ApiError, Error, Result};
pub use models::{
    BankLogo, BankRecord, BatchResult, BbanField, FormatSpec, ParentCompany, PaymentCheck,
    PaymentWarning, RegisteredOffice, SchemeParticipation, ValidationResult,
};
pub use payment_qr::{PaymentQr, QrFormat};
