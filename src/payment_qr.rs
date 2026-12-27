use serde::Serialize;

/// What a payment QR code carries, for [`crate::Client::payment_qr`].
///
/// ```
/// use ibanchecker::{PaymentQr, QrFormat};
///
/// let code = PaymentQr::new("DE89370400440532013000", "Example GmbH")
///     .amount("49.90")
///     .reference("Invoice 2026-118")
///     .format(QrFormat::Png)
///     .size(512);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PaymentQr {
    iban: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    amount: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reference: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    structured_reference: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bic: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    purpose: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    info: Option<String>,
    format: QrFormat,
    size: u32,
}

/// The kind of image [`crate::Client::payment_qr`] returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum QrFormat {
    /// An SVG, the default.
    #[default]
    Svg,
    /// A PNG.
    Png,
}

impl PaymentQr {
    /// A code for a SEPA account. `name` is the beneficiary, up to 70
    /// characters.
    pub fn new(iban: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            iban: iban.into(),
            name: name.into(),
            amount: None,
            reference: None,
            structured_reference: None,
            bic: None,
            purpose: None,
            info: None,
            format: QrFormat::Svg,
            size: 512,
        }
    }

    /// The amount in euros, 0.01 to 999999999.99, written as `"49.90"`.
    pub fn amount(mut self, amount: impl Into<String>) -> Self {
        self.amount = Some(amount.into());
        self
    }

    /// Free text, up to 140 characters. A code carries this or
    /// [`PaymentQr::structured_reference`], not both.
    pub fn reference(mut self, reference: impl Into<String>) -> Self {
        self.reference = Some(reference.into());
        self
    }

    /// An ISO 11649 reference (`RF...`), instead of [`PaymentQr::reference`].
    pub fn structured_reference(mut self, reference: impl Into<String>) -> Self {
        self.structured_reference = Some(reference.into());
        self
    }

    /// The bank's BIC. Needed for an account outside the EEA whose bank the API
    /// does not hold.
    pub fn bic(mut self, bic: impl Into<String>) -> Self {
        self.bic = Some(bic.into());
        self
    }

    /// A purpose code of up to four characters.
    pub fn purpose(mut self, purpose: impl Into<String>) -> Self {
        self.purpose = Some(purpose.into());
        self
    }

    /// A note to the payer, up to 70 characters.
    pub fn info(mut self, info: impl Into<String>) -> Self {
        self.info = Some(info.into());
        self
    }

    /// The kind of image, [`QrFormat::Svg`] unless set.
    pub fn format(mut self, format: QrFormat) -> Self {
        self.format = format;
        self
    }

    /// The width in pixels, 128 to 2048. 512 unless set.
    pub fn size(mut self, size: u32) -> Self {
        self.size = size;
        self
    }
}
