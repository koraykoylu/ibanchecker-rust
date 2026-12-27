use serde::{de::Error as _, Deserialize, Deserializer};
use serde_json::Value;

/// Declares a response model and its `Deserialize`.
///
/// Each model keeps the untouched response body in `raw`, so a field added to
/// the API later is reachable without waiting for a client release. Serde
/// cannot both fill a struct and hand back the document it read, so the
/// generated impl reads a `Value` first and populates a private mirror from
/// it. The mirror is generated from the same field list rather than written
/// out, which is the point: two hand-kept lists would drift the first time
/// someone added a field to one of them.
macro_rules! model {
    (
        $(#[$meta:meta])*
        pub struct $name:ident {
            $($(#[$field_meta:meta])* pub $field:ident : $ty:ty),* $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq)]
        pub struct $name {
            $($(#[$field_meta])* pub $field: $ty,)*

            /// The untouched response body.
            pub raw: Value,
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                // Every field is read as an Option and then unwrapped to its
                // default. A missing key and an explicit null are different
                // things to serde, and the API sends both: `branch_code` comes
                // back as null when a country's format has no branch. Reading
                // the field as its own type would take the null as a type
                // error and fail the whole response.
                #[derive(Deserialize)]
                struct Fields {
                    $(
                        $(#[$field_meta])*
                        #[serde(default)]
                        $field: Option<$ty>,
                    )*
                }

                let raw = Value::deserialize(deserializer)?;
                let fields: Fields = serde_json::from_value(raw.clone()).map_err(D::Error::custom)?;

                Ok($name {
                    $($field: fields.$field.unwrap_or_default(),)*
                    raw,
                })
            }
        }
    };
}

// Tri-state fields are Option<bool> on purpose. The API distinguishes false
// from absent, and None means "not known for this IBAN", which is not the same
// answer as Some(false).

model! {
    /// The bank's logo as the ibanchecker.cash result card shows it. The logos
    /// are the banks' trademarks, provided to identify the bank.
    pub struct BankLogo {
        /// The file to draw on a light background.
        pub on_light: String,
        /// The file to draw on a dark background; the same URL as `on_light`
        /// when one file reads on both.
        pub on_dark: String,
        /// True when `on_dark` has no dark variant: on a dark surface, draw it
        /// on a light chip.
        pub dark_needs_light_backing: bool,
        /// `svg`, `png` or `webp`.
        pub format: String,
    }
}

model! {
    /// One thing to read before paying the account.
    pub struct PaymentWarning {
        /// `BANK_MERGED`, `BANK_CLOSED`, `BANK_CODE_WITHDRAWN`, `BANK_NOTICE`,
        /// `SORT_CODE_MISMATCH` or `NATIONAL_CHECK_FAILED`.
        pub code: String,
        /// What it means, in words.
        pub message: String,
        /// The bank that took over, empty when none is held.
        pub successor: String,
        /// The address the notice comes from, empty when none is held.
        pub source: String,
    }
}

model! {
    /// The bank's standing and the warnings a payer should read.
    ///
    /// None of it changes `valid`, and it does not say whether the account
    /// exists or whose it is.
    pub struct PaymentCheck {
        /// `active`, `merged` or `closed`, and empty when no bank is held for
        /// the code.
        pub bank_status: String,
        /// `Some(true)` when the national register has withdrawn the bank code
        /// while the institution goes on. `None` when no bank is held.
        pub bank_code_withdrawn: Option<bool>,
        /// What to read before paying, empty when there is nothing.
        pub warnings: Vec<PaymentWarning>,
    }
}

model! {
    /// The bank's place in the EPC registers on the day of the call.
    ///
    /// A flag is `None` when it is not known, and all five are `None` for a bank
    /// that has closed or merged.
    pub struct SchemeParticipation {
        /// SEPA Credit Transfer.
        pub sct: Option<bool>,
        /// SEPA Instant Credit Transfer.
        pub sct_inst: Option<bool>,
        /// SEPA Direct Debit Core.
        pub sdd_core: Option<bool>,
        /// SEPA Direct Debit B2B.
        pub sdd_b2b: Option<bool>,
        /// Verification of Payee, as a responding bank that is ready for
        /// operations.
        pub vop: Option<bool>,
    }
}

model! {
    /// The result of validating one IBAN.
    ///
    /// `valid` is the primary flag. When it is false only `iban`, `formatted`,
    /// `country`, `country_name`, `error` and `error_code` are populated.
    pub struct ValidationResult {
        /// Whether the IBAN passes the ISO 13616 check digit, the country's
        /// length and the country's BBAN structure.
        pub valid: bool,
        /// The IBAN as submitted, with spaces removed and letters uppercased.
        pub iban: String,
        /// The IBAN in groups of four, the way it is written on paper.
        pub formatted: String,
        /// The two ISO 13616 check digits, positions three and four.
        pub check_digits: String,
        /// The Basic Bank Account Number: everything after the check digits.
        pub bban: String,
        /// The ISO 3166-1 alpha-2 country code, positions one and two.
        pub country: String,
        /// The country's name in English.
        pub country_name: String,

        /// The institution the bank code resolves to, empty when it is not in
        /// the directory.
        pub bank_name: String,
        /// How the institution is classified, such as `private` or `central`.
        pub bank_type: String,
        /// The institution's BIC, 8 or 11 characters.
        pub bic: String,
        /// The city on record for the institution.
        pub bank_city: String,
        /// The bank's logo, `None` when no verified logo is held for it.
        pub bank_logo: Option<BankLogo>,
        /// The domestic bank identifier carried inside the BBAN.
        pub bank_code: String,
        /// The branch identifier, where the country's format has one.
        pub branch_code: String,
        /// The account number carried inside the BBAN.
        pub account_number: String,

        /// A domestic account check digit run on top of the ISO 13616
        /// checksum, such as Germany's per-bank Prüfziffer or the UK
        /// sort-code and account modulus check.
        ///
        /// It is advisory: an IBAN with `valid` true is a valid IBAN whatever
        /// this says. `Some(false)` usually means a transcription error in the
        /// account number. `None` where the country has no such scheme.
        pub national_check_valid: Option<bool>,

        /// The country's ISO 4217 currency code.
        pub currency: String,
        /// The currency's name in English.
        pub currency_name: String,
        /// Which rails the country can be paid over, such as `SEPA+SWIFT`.
        pub transfer_type: String,

        /// Whether the IBAN's country is in the SEPA zone. `None` when the API
        /// did not say.
        pub sepa: Option<bool>,
        /// The country's flag, as an emoji.
        pub flag: String,

        /// What to read before paying the account. Comes with the Basic plan and
        /// above; `None` below it, on trial calls and on an invalid IBAN.
        pub payment_check: Option<PaymentCheck>,
        /// The bank's place in the EPC registers. Comes with the Starter plan
        /// and above; `None` below it, on trial calls, on an invalid IBAN and
        /// when the bank is not in the directory.
        pub schemes: Option<SchemeParticipation>,

        /// Why `valid` is false, in words.
        pub error: String,
        /// Why `valid` is false, as a code such as `INVALID_COUNTRY`.
        pub error_code: String,
    }
}

model! {
    /// The result of a bulk validation or a text extraction. Results come back
    /// in the same order as the input.
    pub struct BatchResult {
        /// How many IBANs came back.
        pub count: u32,
        /// How many of them are valid.
        pub valid_count: u32,
        /// How many of them are not.
        pub invalid_count: u32,
        /// One result per IBAN, in input order.
        pub results: Vec<ValidationResult>,
    }
}

model! {
    /// One segment of a country's BBAN, in the order it appears in the IBAN.
    pub struct BbanField {
        /// What the country calls this segment, such as `BLZ`.
        pub label: String,
        /// How many characters it occupies.
        pub length: u32,
        /// The character class it accepts, such as `numeric`.
        pub r#type: String,
        /// What the segment identifies, in words.
        pub description: String,
    }
}

model! {
    /// The IBAN format specification for one country.
    pub struct FormatSpec {
        /// The ISO 3166-1 alpha-2 country code.
        pub country_code: String,
        /// The country's name in English.
        pub country_name: String,
        /// The total IBAN length for this country.
        pub length: u32,
        /// The country's ISO 4217 currency code.
        pub currency: String,
        /// The currency's name in English.
        pub currency_name: String,
        /// Whether the country is in the SEPA zone.
        pub sepa: Option<bool>,
        /// Whether the country is in the SWIFT IBAN Registry.
        pub swift: Option<bool>,
        /// The format as a mask, such as `DEkk nnnn nnnn nnnn nnnn nn`.
        pub format_string: String,
        /// The registry's own sample IBAN. Structurally valid, not a real
        /// account, and its bank code often belongs to no institution.
        pub example: String,
        /// The BBAN broken into its segments, in order.
        pub bban_fields: Vec<BbanField>,
    }
}

model! {
    /// The registered office as a public register gives it. For a foreign bank's
    /// branch it can be the bank's office abroad.
    pub struct RegisteredOffice {
        /// The whole address on one line.
        pub address: String,
        /// The postal code.
        pub postal_code: String,
        /// The city.
        pub city: String,
        /// The ISO 3166-1 alpha-2 country code.
        pub country_code: String,
        /// `gleif`, or `giava` for Banca d'Italia's register.
        pub source: String,
    }
}

model! {
    /// The group a bank belongs to.
    pub struct ParentCompany {
        /// The name it is known by.
        pub name: String,
        /// Its legal name, where one is held apart from `name`.
        pub legal_name: String,
        /// The ISO 3166-1 alpha-2 country code.
        pub country_code: String,
        /// The country's name in English.
        pub country_name: String,
        /// Its Legal Entity Identifier.
        pub lei: String,
    }
}

model! {
    /// The institution behind a SWIFT/BIC code.
    pub struct BankRecord {
        /// The full BIC, 8 or 11 characters.
        pub bic: String,
        /// The first eight characters. They usually identify one institution,
        /// but in some banking networks the member banks share them.
        pub bic8: String,
        /// The institution code, characters one to four.
        pub bank_code: String,
        /// The country code, characters five and six.
        pub country_code: String,
        /// The location code, characters seven and eight.
        pub location_code: String,
        /// The branch code, characters nine to eleven, where the BIC has one. In
        /// some banking networks it tells member banks apart, not branches.
        pub branch_code: String,
        /// The institution's name.
        pub bank_name: String,
        /// The institution's logo, `None` when no verified logo is held for it.
        pub bank_logo: Option<BankLogo>,
        /// The city on record for it.
        pub city: String,
        /// The country's name in English.
        pub country_name: String,
        /// Whether the institution is registered for SEPA schemes.
        pub sepa: Option<bool>,
        /// How the institution is classified, such as `private` or `central`.
        pub r#type: String,
        /// Whether the institution is `active`, `merged` or `closed`.
        pub status: String,
        /// The street address held for it.
        pub address: String,
        /// The postal code of `address`.
        pub postal_code: String,
        /// Its place in the EPC registers.
        pub schemes: Option<SchemeParticipation>,
        /// The Legal Entity Identifier GLEIF maps to the BIC.
        pub lei: String,
        /// The date a lapsed LEI registration fell due, as `YYYY-MM-DD`, and
        /// empty while it is current.
        pub lei_lapsed_since: String,
        /// The registered office, `None` when none is held.
        pub registered_office: Option<RegisteredOffice>,
        /// The group it belongs to. `None` when no parent is held, which does
        /// not mean the bank is independent.
        pub parent_company: Option<ParentCompany>,
    }
}
