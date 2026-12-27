use ibanchecker::{Client, Error, PaymentQr, QrFormat};
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

/// Starts a server that replays one response for anything, and a client
/// pointed at it.
async fn server_replying(status: u16, body: serde_json::Value) -> (MockServer, Client) {
    let server = MockServer::start().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(ResponseTemplate::new(status).set_body_json(body))
        .mount(&server)
        .await;
    let client = Client::builder().base_url(server.uri()).build().unwrap();
    (server, client)
}

async fn server_replying_raw(status: u16, body: &str) -> (MockServer, Client) {
    let server = MockServer::start().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(ResponseTemplate::new(status).set_body_string(body))
        .mount(&server)
        .await;
    let client = Client::builder().base_url(server.uri()).build().unwrap();
    (server, client)
}

async fn last_request(server: &MockServer) -> Request {
    server
        .received_requests()
        .await
        .expect("the server records requests")
        .pop()
        .expect("the client made a request")
}

#[tokio::test]
async fn validate_returns_a_populated_result() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/validate"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "valid": true,
            "iban": "DE89370400440532013000",
            "formatted": "DE89 3704 0044 0532 0130 00",
            "country": "DE",
            "country_name": "Germany",
            "bank_name": "Commerzbank AG Cologne",
            "bic": "COBADEFFXXX",
            "bank_city": "Köln",
            "bank_logo": {
                "on_light": "https://logos.ibanchecker.cash/logos/COBADEFF-dark.svg",
                "on_dark": "https://logos.ibanchecker.cash/logos/COBADEFF-light.svg",
                "dark_needs_light_backing": false,
                "format": "svg"
            },
            "sepa": true,
            "national_check_valid": true
        })))
        .mount(&server)
        .await;

    let client = Client::builder().base_url(server.uri()).build().unwrap();
    let result = client
        .validate("DE89 3704 0044 0532 0130 00")
        .await
        .unwrap();

    assert!(result.valid);
    assert_eq!(result.country_name, "Germany");
    assert_eq!(result.bic, "COBADEFFXXX");
    assert_eq!(result.bank_city, "Köln");
    let logo = result.bank_logo.as_ref().expect("a logo");
    assert_eq!(
        logo.on_dark,
        "https://logos.ibanchecker.cash/logos/COBADEFF-light.svg"
    );
    assert!(!logo.dark_needs_light_backing);
    assert_eq!(logo.format, "svg");
    assert_eq!(result.sepa, Some(true));
    assert_eq!(result.national_check_valid, Some(true));
    assert_eq!(result.raw["iban"], "DE89370400440532013000");

    let request = last_request(&server).await;
    assert_eq!(request.url.path(), "/validate");
    assert_eq!(
        request.body_json::<serde_json::Value>().unwrap(),
        json!({ "iban": "DE89 3704 0044 0532 0130 00" })
    );
    assert_eq!(
        request.headers.get("content-type").unwrap(),
        "application/json"
    );
}

#[tokio::test]
async fn a_malformed_iban_is_a_result_not_an_error() {
    let (_server, client) = server_replying(
        200,
        json!({
            "valid": false,
            "iban": "XX00",
            "country": "XX",
            "error": "\"XX\" is not a recognized IBAN country code.",
            "error_code": "INVALID_COUNTRY"
        }),
    )
    .await;

    let result = client.validate("XX00").await.unwrap();

    assert!(!result.valid);
    assert_eq!(result.error_code, "INVALID_COUNTRY");
    assert_eq!(result.national_check_valid, None);
    assert_eq!(result.bank_name, "");
}

/// The API sends an explicit null for a field a country's format does not
/// have, rather than omitting the key. Serde treats those as different things,
/// and a suite whose fixtures only omit keys will pass while production fails.
#[tokio::test]
async fn explicit_nulls_are_read_as_absent() {
    let (_server, client) = server_replying(
        200,
        json!({
            "valid": true,
            "iban": "DE89370400440532013000",
            "branch_code": null,
            "bank_name": null,
            "national_check_valid": null,
            "sepa": null
        }),
    )
    .await;

    let result = client.validate("DE89370400440532013000").await.unwrap();

    assert_eq!(result.branch_code, "");
    assert_eq!(result.bank_name, "");
    assert_eq!(result.national_check_valid, None);
    assert_eq!(result.sepa, None);
    assert!(result.raw["branch_code"].is_null(), "raw keeps the null");
}

/// The same for a list and for the nested models inside one.
#[tokio::test]
async fn explicit_nulls_are_read_as_absent_in_nested_models() {
    let (_server, client) = server_replying(
        200,
        json!({
            "country_code": "DE",
            "length": 22,
            "bban_fields": [{ "label": "BLZ", "length": 8, "type": null, "description": null }],
            "sepa": null
        }),
    )
    .await;

    let spec = client.country_format("DE").await.unwrap();

    assert_eq!(spec.sepa, None);
    assert_eq!(spec.bban_fields.len(), 1);
    assert_eq!(spec.bban_fields[0].r#type, "");
    assert_eq!(spec.bban_fields[0].description, "");
}

#[tokio::test]
async fn a_null_list_is_read_as_empty() {
    let (_server, client) = server_replying(200, json!({ "count": 0, "results": null })).await;

    let batch = client.validate_bulk(["DE89"]).await.unwrap();
    assert!(batch.results.is_empty());
}

#[tokio::test]
async fn a_national_check_of_false_is_not_absent() {
    let (_server, client) = server_replying(
        200,
        json!({ "valid": true, "iban": "DE84100100100532013000", "national_check_valid": false }),
    )
    .await;

    let result = client.validate("DE84100100100532013000").await.unwrap();
    assert_eq!(result.national_check_valid, Some(false));
}

#[tokio::test]
async fn the_api_key_becomes_a_bearer_header_and_is_omitted_without_one() {
    let server = MockServer::start().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "valid": true, "iban": "DE89" })),
        )
        .mount(&server)
        .await;

    let with_key = Client::builder()
        .base_url(server.uri())
        .api_key("iban_test_key")
        .build()
        .unwrap();
    with_key.validate("DE89").await.unwrap();
    assert_eq!(
        last_request(&server)
            .await
            .headers
            .get("authorization")
            .unwrap(),
        "Bearer iban_test_key"
    );

    let without_key = Client::builder().base_url(server.uri()).build().unwrap();
    without_key.validate("DE89").await.unwrap();
    assert!(last_request(&server)
        .await
        .headers
        .get("authorization")
        .is_none());

    // An empty key is the same as no key.
    let empty_key = Client::builder()
        .base_url(server.uri())
        .api_key("")
        .build()
        .unwrap();
    empty_key.validate("DE89").await.unwrap();
    assert!(last_request(&server)
        .await
        .headers
        .get("authorization")
        .is_none());
}

#[tokio::test]
async fn the_user_agent_carries_the_client_version() {
    let (server, client) = server_replying(200, json!({ "valid": true, "iban": "DE89" })).await;
    client.validate("DE89").await.unwrap();

    assert_eq!(
        last_request(&server)
            .await
            .headers
            .get("user-agent")
            .unwrap(),
        &format!("ibanchecker-rust/{}", ibanchecker::VERSION)
    );
}

#[tokio::test]
async fn validate_bulk_keeps_input_order_and_counts() {
    let (server, client) = server_replying(
        200,
        json!({
            "count": 2, "valid_count": 1, "invalid_count": 1,
            "results": [
                { "valid": true, "iban": "DE89370400440532013000" },
                { "valid": false, "iban": "XX00" }
            ]
        }),
    )
    .await;

    let batch = client
        .validate_bulk(["DE89370400440532013000", "XX00"])
        .await
        .unwrap();

    assert_eq!(
        (batch.count, batch.valid_count, batch.invalid_count),
        (2, 1, 1)
    );
    assert_eq!(batch.results.len(), 2);
    assert_eq!(batch.results[0].iban, "DE89370400440532013000");
    assert_eq!(batch.results[1].iban, "XX00");
    assert_eq!(
        batch.results[0].raw["iban"], "DE89370400440532013000",
        "nested results should keep their own raw"
    );

    assert_eq!(
        last_request(&server)
            .await
            .body_json::<serde_json::Value>()
            .unwrap(),
        json!({ "ibans": ["DE89370400440532013000", "XX00"] })
    );
}

#[tokio::test]
async fn validate_bulk_sends_an_empty_array_not_null() {
    let (server, client) = server_replying(200, json!({ "count": 0, "results": [] })).await;
    client.validate_bulk(Vec::<String>::new()).await.unwrap();

    assert_eq!(
        last_request(&server)
            .await
            .body_json::<serde_json::Value>()
            .unwrap(),
        json!({ "ibans": [] })
    );
}

#[tokio::test]
async fn extract_reads_ibans_out_of_text() {
    let (server, client) = server_replying(
        200,
        json!({
            "count": 1, "valid_count": 1, "invalid_count": 0,
            "results": [{
                "valid": true,
                "iban": "DE89370400440532013000",
                "bank_name": "Commerzbank AG Cologne"
            }]
        }),
    )
    .await;

    let batch = client
        .extract("Please wire to DE89 3704 0044 0532 0130 00 by Friday.")
        .await
        .unwrap();

    assert_eq!(batch.results.len(), 1);
    assert_eq!(batch.results[0].bank_name, "Commerzbank AG Cologne");
    assert_eq!(last_request(&server).await.url.path(), "/extract");
}

#[tokio::test]
async fn country_format_parses_bban_fields() {
    let (server, client) = server_replying(
        200,
        json!({
            "country_code": "DE", "country_name": "Germany", "length": 22,
            "sepa": true, "swift": true, "example": "DE89370400440532013000",
            "bban_fields": [
                { "label": "BLZ", "length": 8, "type": "numeric", "description": "8-digit Bankleitzahl" },
                { "label": "Account No.", "length": 10, "type": "numeric" }
            ]
        }),
    )
    .await;

    let spec = client.country_format("DE").await.unwrap();

    assert_eq!(spec.length, 22);
    assert_eq!(spec.sepa, Some(true));
    assert_eq!(spec.bban_fields.len(), 2);
    assert_eq!(spec.bban_fields[0].label, "BLZ");
    assert_eq!(spec.bban_fields[0].length, 8);
    assert_eq!(spec.bban_fields[0].r#type, "numeric");
    assert_eq!(spec.bban_fields[1].description, "");

    let request = last_request(&server).await;
    assert_eq!(request.method.as_str(), "GET");
    assert_eq!(
        request.url.path(),
        "/formats/de",
        "the country code should be lowercased"
    );
    assert!(request.body.is_empty(), "a GET should send no body");
}

#[tokio::test]
async fn lookup_bic_uppercases_the_path() {
    let (server, client) = server_replying(
        200,
        json!({
            "bic": "DEUTDEFFXXX", "bic8": "DEUTDEFF",
            "bank_name": "Deutsche Bank AG Frankfurt", "city": "FRANKFURT AM MAIN",
            "sepa": true, "type": "private", "status": "active"
        }),
    )
    .await;

    let bank = client.lookup_bic("deutdeff").await.unwrap();

    assert_eq!(bank.bank_name, "Deutsche Bank AG Frankfurt");
    assert_eq!(bank.bic8, "DEUTDEFF");
    assert_eq!(bank.r#type, "private");
    assert_eq!(bank.status, "active");
    assert_eq!(last_request(&server).await.url.path(), "/swift/DEUTDEFF");
}

#[tokio::test]
async fn path_segments_are_escaped() {
    let (server, client) = server_replying(200, json!({ "bic": "X" })).await;
    client.lookup_bic("de/../admin").await.unwrap();

    assert_eq!(
        last_request(&server)
            .await
            .url
            .as_str()
            .rsplit('/')
            .next()
            .unwrap(),
        "DE%2F..%2FADMIN",
        "the separators should not climb out of the segment"
    );
}

#[tokio::test]
async fn error_statuses_map_to_variants() {
    for status in [400u16, 401, 404, 429, 500, 503] {
        let (_server, client) = server_replying(
            status,
            json!({ "error": "nope", "error_code": "SOME_CODE" }),
        )
        .await;

        let err = client.lookup_bic("ZZZZZZZZ").await.unwrap_err();

        let matched = matches!(
            (status, &err),
            (400, Error::BadRequest(_))
                | (401, Error::Authentication(_))
                | (404, Error::NotFound(_))
                | (429, Error::RateLimit(_))
                | (500, Error::Api(_))
                | (503, Error::Api(_))
        );
        assert!(matched, "HTTP {status} produced {err:?}");

        let api = err.api().expect("an API error");
        assert_eq!(api.status, status);
        assert_eq!(api.code, "SOME_CODE");
        assert_eq!(api.message, "nope");
        assert_eq!(api.body.as_ref().unwrap()["error_code"], "SOME_CODE");
        assert_eq!(err.status(), Some(status));
        assert_eq!(err.code(), Some("SOME_CODE"));
        assert!(err.to_string().contains("nope"));
    }
}

#[tokio::test]
async fn an_error_status_without_a_json_body_still_carries_the_status() {
    let (_server, client) = server_replying_raw(502, "<html>bad gateway</html>").await;

    let err = client.validate("DE89").await.unwrap_err();
    assert!(matches!(err, Error::Api(_)));

    let api = err.api().unwrap();
    assert_eq!(api.status, 502);
    assert_eq!(api.message, "HTTP 502");
    assert_eq!(api.code, "");
    assert!(api.body.is_none());
    assert_eq!(err.code(), None);
}

#[tokio::test]
async fn a_non_json_body_on_a_successful_status_is_an_error() {
    let (_server, client) = server_replying_raw(200, "<html>maintenance</html>").await;

    let err = client.validate("DE89").await.unwrap_err();
    assert!(err.to_string().contains("not JSON"), "{err}");
}

#[tokio::test]
async fn an_empty_body_on_a_successful_status_is_an_error() {
    let (_server, client) = server_replying_raw(200, "").await;

    let err = client.validate("DE89").await.unwrap_err();
    assert!(err.to_string().contains("empty body"), "{err}");
}

#[tokio::test]
async fn a_redirect_is_refused_with_the_target_named() {
    let server = MockServer::start().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(
            ResponseTemplate::new(301)
                .insert_header("location", "https://elsewhere.test/api/v1/validate"),
        )
        .mount(&server)
        .await;

    let client = Client::builder().base_url(server.uri()).build().unwrap();
    let err = client.validate("DE89370400440532013000").await.unwrap_err();

    let message = err.to_string();
    assert!(
        message.contains("refusing to follow the redirect"),
        "{message}"
    );
    assert!(
        message.contains("https://elsewhere.test/api/v1/validate"),
        "the target should be named: {message}"
    );
}

#[tokio::test]
async fn the_base_url_drops_a_trailing_slash() {
    let (server, client) = server_replying(200, json!({ "valid": true, "iban": "DE89" })).await;
    let with_slash = Client::builder()
        .base_url(format!("{}/", server.uri()))
        .build()
        .unwrap();

    with_slash.validate("DE89").await.unwrap();
    assert_eq!(
        last_request(&server).await.url.path(),
        "/validate",
        "a doubled slash would show up here"
    );
    drop(client);
}

#[tokio::test]
async fn a_failed_request_is_a_transport_error() {
    // Reserved for documentation by RFC 2606, so it resolves nowhere.
    let client = Client::builder()
        .base_url("https://ibanchecker.invalid/api/v1")
        .build()
        .unwrap();

    let err = client.country_format("de").await.unwrap_err();
    assert!(matches!(err, Error::Transport(_)), "{err:?}");
    assert_eq!(err.api(), None);
    assert_eq!(err.status(), None);
}

#[tokio::test]
async fn a_bank_without_a_logo_has_none() {
    let (_server, client) = server_replying(
        200,
        json!({ "valid": true, "iban": "X", "bank_logo": null }),
    )
    .await;
    assert_eq!(client.validate("X").await.unwrap().bank_logo, None);
    let (_server, client) = server_replying(200, json!({ "valid": true, "iban": "X" })).await;
    assert_eq!(client.validate("X").await.unwrap().bank_logo, None);
    let (_server, client) = server_replying(
        200,
        json!({ "bic": "CFTEMTM1", "bank_logo": {
            "on_light": "a.svg", "on_dark": "b.svg", "dark_needs_light_backing": true, "format": "png"
        } }),
    )
    .await;
    let bank = client.lookup_bic("CFTEMTM1").await.unwrap();
    assert!(bank.bank_logo.unwrap().dark_needs_light_backing);
}

fn merged() -> serde_json::Value {
    json!({
        "valid": true,
        "iban": "ES0200750418150200051332",
        "payment_check": {
            "bank_status": "merged",
            "bank_code_withdrawn": false,
            "warnings": [{
                "code": "BANK_MERGED",
                "message": "Banco Popular was absorbed by Banco Santander.",
                "successor": "Banco Santander",
                "source": "https://www.santander.com/"
            }]
        },
        "schemes": { "sct": null, "sct_inst": null, "sdd_core": null, "sdd_b2b": null, "vop": null }
    })
}

#[tokio::test]
async fn payment_check_and_schemes_are_typed() {
    let (_server, client) = server_replying(200, merged()).await;
    let result = client.validate("ES02").await.unwrap();
    let check = result.payment_check.unwrap();
    assert_eq!(check.bank_status, "merged");
    assert_eq!(check.bank_code_withdrawn, Some(false));
    assert_eq!(check.warnings.len(), 1);
    assert_eq!(check.warnings[0].code, "BANK_MERGED");
    assert_eq!(check.warnings[0].successor, "Banco Santander");
    assert_eq!(check.warnings[0].source, "https://www.santander.com/");
    assert_eq!(result.schemes.unwrap().sct, None);

    let (_server, client) = server_replying(
        200,
        json!({ "valid": true, "iban": "X", "schemes": { "sct": true, "sct_inst": false } }),
    )
    .await;
    let schemes = client.validate("X").await.unwrap().schemes.unwrap();
    assert_eq!(
        (schemes.sct, schemes.sct_inst, schemes.vop),
        (Some(true), Some(false), None)
    );
}

#[tokio::test]
async fn payment_fields_are_none_below_their_plan() {
    for body in [
        json!({ "valid": true, "iban": "X" }),
        json!({ "valid": true, "iban": "X", "payment_check": null, "schemes": null }),
    ] {
        let (_server, client) = server_replying(200, body).await;
        let result = client.validate("X").await.unwrap();
        assert_eq!(result.payment_check, None);
        assert_eq!(result.schemes, None);
    }
}

#[tokio::test]
async fn bulk_sends_an_idempotency_key_only_when_given() {
    let (server, client) = server_replying(
        200,
        json!({ "count": 1, "valid_count": 1, "invalid_count": 0, "results": [merged()] }),
    )
    .await;
    let key = "0f8fad5b-d9cb-469f-a165-70867728950e";
    let batch = client
        .validate_bulk_idempotent(["ES02"], key)
        .await
        .unwrap();
    assert!(batch.results[0].payment_check.is_some());
    let sent = last_request(&server).await;
    assert_eq!(sent.headers.get("idempotency-key").unwrap(), key);
    assert_eq!(
        sent.headers.get("content-type").unwrap(),
        "application/json"
    );
    assert_eq!(sent.headers.get("accept").unwrap(), "application/json");

    client.validate_bulk(["ES02"]).await.unwrap();
    assert!(!last_request(&server)
        .await
        .headers
        .contains_key("idempotency-key"));
}

#[tokio::test]
async fn payment_qr_returns_the_image_untouched() {
    let png = b"\x89PNG\r\n\x1a\n\x00\xff".to_vec();
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/qr"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(png.clone(), "image/png"))
        .mount(&server)
        .await;
    let client = Client::builder().base_url(server.uri()).build().unwrap();
    let code = PaymentQr::new("DE89370400440532013000", "Example GmbH")
        .amount("49.90")
        .structured_reference("RF18539007547034")
        .format(QrFormat::Png);

    assert_eq!(client.payment_qr(&code).await.unwrap(), png);
    let sent = last_request(&server).await;
    assert_eq!(sent.headers.get_all("accept").iter().count(), 1);
    assert_eq!(
        sent.body_json::<serde_json::Value>().unwrap(),
        json!({
            "iban": "DE89370400440532013000",
            "name": "Example GmbH",
            "amount": "49.90",
            "structured_reference": "RF18539007547034",
            "format": "png",
            "size": 512
        })
    );
}

#[tokio::test]
async fn a_refused_qr_field_is_named() {
    let (_server, client) = server_replying(
        400,
        json!({ "error": "Too large.", "error_code": "INVALID_QR_FIELD", "field": "amount" }),
    )
    .await;
    let code = PaymentQr::new("DE89370400440532013000", "Example GmbH").amount("1000000000000");
    match client.payment_qr(&code).await {
        Err(Error::BadRequest(api)) => {
            assert_eq!(api.code, "INVALID_QR_FIELD");
            assert_eq!(api.body.unwrap()["field"], "amount");
        }
        other => panic!("want BadRequest, got {other:?}"),
    }
}

#[tokio::test]
async fn lookup_bic_carries_the_register_fields() {
    let (_server, client) = server_replying(
        200,
        json!({
            "bic": "HYVEDEMM", "address": "Arabellastraße 12", "postal_code": "81925",
            "schemes": { "sct": true, "sct_inst": true, "sdd_core": true, "sdd_b2b": true, "vop": true },
            "lei": "2ZCNRR8UK83OBTEK2170", "lei_lapsed_since": null,
            "registered_office": {
                "address": "Arabellastr. 12, 81925 München", "postal_code": "81925",
                "city": "München", "country_code": "DE", "source": "gleif"
            },
            "parent_company": {
                "name": "UniCredit S.p.A.", "legal_name": null, "country_code": "IT",
                "country_name": "Italy", "lei": "549300TRUWO2CD2G5692"
            }
        }),
    )
    .await;
    let bank = client.lookup_bic("HYVEDEMM").await.unwrap();
    assert_eq!(bank.schemes.unwrap().vop, Some(true));
    assert_eq!(bank.postal_code, "81925");
    assert_eq!(bank.lei_lapsed_since, "");
    assert_eq!(bank.registered_office.unwrap().city, "München");
    assert_eq!(bank.parent_company.unwrap().name, "UniCredit S.p.A.");
}
