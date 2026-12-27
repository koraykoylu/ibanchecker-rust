# Changelog

## 0.3.0

- `payment_check` on `ValidationResult` (Basic plan and above): the bank's status, whether its code has been withdrawn, and the warnings to read before paying the account, each with its source where one is held
- `schemes` on `ValidationResult` (Starter plan and above) and on `BankRecord`: the bank's place in the EPC registers for SCT, SCT Inst, SDD Core, SDD B2B and Verification of Payee
- `payment_qr`, with `PaymentQr` and `QrFormat`: the EPC payment QR code (GiroCode) for a SEPA account, as an SVG or PNG image
- `validate_bulk_idempotent`: `validate_bulk` with an idempotency key, so a call that timed out can be sent again without being charged twice
- `address`, `postal_code`, `lei`, `lei_lapsed_since`, `registered_office` and `parent_company` on `BankRecord`
- Breaking only for code that builds `ValidationResult` or `BankRecord` itself with a struct literal: the new fields have to be named there
- One bulk call takes 500 IBANs on the Basic plan, 2,500 on Starter and 10,000 on Growth and Enterprise. The limit is the API's, so earlier versions of this crate have it too

## 0.2.1

Documentation only; the client's behaviour is unchanged.

- The limit of 100 requests an hour on `country_format` is per IP and applies with or without a key
- The monthly quota is shared by all keys of the same email address
- The error docs name HTTP 400 (an empty IBAN passed to `validate` included) and HTTP 404 beside the other refusals
- Bank logos come with the Basic plan and above; on the Free plan and on trial calls the logo field is empty
- The field docs of `BankRecord` and `ValidationResult` no longer say that a BIC's first eight characters always identify one institution, or that its last three always name a branch: in some banking networks they are shared by, or tell apart, member banks

## 0.2.0

- `bank_logo: Option<BankLogo>` on `ValidationResult` and `BankRecord`: the bank's logo, from the API's new `bank_logo` field on validation, bulk validation, extraction and BIC lookup. It holds a file for light and for dark backgrounds, whether the dark file needs a light backing, and the format; it is empty when no verified logo is held for the bank

## 0.1.2

Documentation for the API's plan requirements, live since 27 September 2026.

- Every method except `country_format` needs an API key. `lookup_bic` used to
  work without one; without a key the API now answers 401 and the client
  returns `Error::Authentication`
- What a key can call follows its plan: a free key covers `validate` only,
  100 requests a month; `validate_bulk` and `lookup_bic` need Basic or above;
  `extract` needs Growth or above
- A call outside the key's plan gets 403 `PLAN_REQUIRED` with `required_plan`
  and `upgrade_url` in the body; the client returns it as `Error::Api`, with
  the status and code in its `ApiError`
- A key whose email address has a verified account at
  https://ibanchecker.cash/dashboard can try the methods its plan lacks:
  `validate_bulk` up to 10 IBANs per call, `lookup_bic`, and `extract` up to
  5,000 characters per call. Over the trial size the API answers 400
  `TOO_MANY_IBANS` or `TEXT_TOO_LONG`
- `validate_bulk` counts one request per IBAN and `extract` one per IBAN
  found, at least one per call; a call that costs more than the requests left
  this month gets 429 `QUOTA_EXCEEDED`
- `country_format` still works without a key, limited to 100 requests an hour
  per IP; that hourly limit no longer covers BIC lookups

The client's behaviour does not change.

## 0.1.1

Documentation for the API's key requirement, live since 27 September 2026.
No change in behaviour.

- `validate`, `validate_bulk` and `extract` need an API key; without one the
  API answers 401 and the client returns `Error::Authentication`. The README
  quick start and the crate docs now build the client with a key
- A free key covers 100 requests a month; over the quota the API answers 429
  `QUOTA_EXCEEDED` with `retry_after` and `upgrade_url` in the body
- `country_format` and `lookup_bic` still work without a key, limited to 100
  requests an hour per IP

## 0.1.0

First release.

- `validate`, `validate_bulk`, `extract`, `country_format` and `lookup_bic`,
  all async
- Typed models for every response, with the raw body kept in `raw`
- An `Error` enum for 400, 401, 404, 429, other statuses and transport
  failures, each carrying the status, the code and the decoded body; a
  malformed IBAN is a result with `valid` false, never an error
- Tri-state API fields are `Option<bool>`, so absent stays distinguishable
  from false, and an explicit null reads the same as an absent key
- `rustls` rather than native TLS, so no system OpenSSL is needed
