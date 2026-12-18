//! Pure-Rust Let's Encrypt certificate inspection (no shell / openssl binary).
//!
//! Parses the leaf X.509 certificate from a PEM `fullchain.pem` file using a
//! minimal DER reader to expose validity dates and SAN-covered domains.

use std::path::{Path, PathBuf};

use base64::Engine as _;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;

use crate::ProvisioningError;

/// Default Let's Encrypt storage root (Certbot `live/<name>/` layout).
pub const DEFAULT_LETSENCRYPT_DIR: &str = "/etc/letsencrypt";

fn cert_err(msg: impl Into<String>) -> ProvisioningError {
    ProvisioningError::Certificate(msg.into())
}

/// Returns the Let's Encrypt storage root, overridable via `RED_UNION_LETSENCRYPT_DIR`
/// for testing or non-standard Certbot layouts.
#[must_use]
pub fn letsencrypt_dir_from_env() -> PathBuf {
    std::env::var("RED_UNION_LETSENCRYPT_DIR")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_LETSENCRYPT_DIR))
}

/// Parsed leaf certificate attributes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CertificateInfo {
    pub not_before: DateTime<Utc>,
    pub not_after: DateTime<Utc>,
    /// SAN dNSName entries in certificate order (falls back to subject CN when no SAN).
    pub covered_domains: Vec<String>,
}

/// Result of inspecting `/etc/letsencrypt/live/<domain>/{fullchain,privkey}.pem`.
#[derive(Debug, Clone)]
pub struct LiveCertificate {
    pub cert_path: PathBuf,
    pub key_path: PathBuf,
    pub cert_file_present: bool,
    pub key_file_present: bool,
    pub info: Option<CertificateInfo>,
    pub parse_error: Option<String>,
}

impl LiveCertificate {
    /// True when both files exist and the leaf certificate parsed successfully.
    #[must_use]
    pub fn is_usable(&self) -> bool {
        self.cert_file_present && self.key_file_present && self.info.is_some()
    }
}

/// Inspects the Certbot live directory for `domain` under `letsencrypt_dir`.
#[must_use]
pub fn inspect_live_certificate(letsencrypt_dir: &Path, domain: &str) -> LiveCertificate {
    let live_dir = letsencrypt_dir.join("live").join(domain);
    let cert_path = live_dir.join("fullchain.pem");
    let key_path = live_dir.join("privkey.pem");
    let cert_file_present = cert_path.is_file();
    let key_file_present = key_path.is_file();

    let mut info = None;
    let mut parse_error = None;
    if cert_file_present {
        match std::fs::read_to_string(&cert_path) {
            Ok(pem) => match parse_certificate_pem(&pem) {
                Ok(parsed) => info = Some(parsed),
                Err(err) => parse_error = Some(err.to_string()),
            },
            Err(err) => parse_error = Some(format!("failed to read certificate: {err}")),
        }
    }

    LiveCertificate {
        cert_path,
        key_path,
        cert_file_present,
        key_file_present,
        info,
        parse_error,
    }
}

/// Extracts the first `CERTIFICATE` PEM block and parses the leaf X.509 certificate.
pub fn parse_certificate_pem(pem: &str) -> Result<CertificateInfo, ProvisioningError> {
    let der = decode_certificate_pem(pem)?;
    parse_certificate_der(&der)
}

/// Decodes the first PEM `CERTIFICATE` block into DER bytes.
pub fn decode_certificate_pem(pem: &str) -> Result<Vec<u8>, ProvisioningError> {
    const BEGIN: &str = "-----BEGIN CERTIFICATE-----";
    const END: &str = "-----END CERTIFICATE-----";
    let start = pem
        .find(BEGIN)
        .ok_or_else(|| cert_err("PEM data does not contain a CERTIFICATE block"))?;
    let after_begin = &pem[start + BEGIN.len()..];
    let end = after_begin
        .find(END)
        .ok_or_else(|| cert_err("PEM CERTIFICATE block is missing its END marker"))?;
    let b64: String = after_begin[..end]
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    base64::engine::general_purpose::STANDARD
        .decode(b64.as_bytes())
        .map_err(|e| cert_err(format!("invalid certificate PEM base64: {e}")))
}

/// Parses an X.509 certificate DER structure, returning validity and SAN domains.
pub fn parse_certificate_der(der: &[u8]) -> Result<CertificateInfo, ProvisioningError> {
    let mut outer = DerReader::new(der);
    let cert_seq = outer.expect(0x30)?;

    let mut cert = DerReader::new(cert_seq);
    let tbs = cert.expect(0x30)?;
    // signatureAlgorithm
    let _ = cert.expect(0x30)?;

    let mut tbs_rd = DerReader::new(tbs);
    let (mut tag, mut content) = tbs_rd.read_tlv()?;
    if tag == 0xA0 {
        // Explicit [0] version
        let next = tbs_rd.read_tlv()?;
        tag = next.0;
        content = next.1;
    }
    if tag != 0x02 {
        return Err(cert_err("malformed TBSCertificate: missing serialNumber"));
    }
    let _ = content;
    // signature (AlgorithmIdentifier)
    let _ = tbs_rd.expect(0x30)?;
    // issuer (Name)
    let _ = tbs_rd.expect(0x30)?;

    // validity
    let validity = tbs_rd.expect(0x30)?;
    let mut validity_rd = DerReader::new(validity);
    let (nb_tag, nb_raw) = validity_rd.read_tlv()?;
    let (na_tag, na_raw) = validity_rd.read_tlv()?;
    let not_before = parse_x509_time(nb_tag, nb_raw)?;
    let not_after = parse_x509_time(na_tag, na_raw)?;

    // subject
    let subject = tbs_rd.expect(0x30)?;
    let subject_cn = extract_common_name(subject);

    // subjectPublicKeyInfo
    let _ = tbs_rd.expect(0x30)?;

    let mut san: Vec<String> = Vec::new();
    while !tbs_rd.is_empty() {
        let (ext_tag, ext_blob) = tbs_rd.read_tlv()?;
        if ext_tag == 0xA3 {
            san = parse_san_extension(ext_blob)?;
        }
    }

    let covered_domains = if san.is_empty() {
        subject_cn.into_iter().collect()
    } else {
        san
    };

    Ok(CertificateInfo {
        not_before,
        not_after,
        covered_domains,
    })
}

fn parse_san_extension(ext_wrap: &[u8]) -> Result<Vec<String>, ProvisioningError> {
    let mut wrap = DerReader::new(ext_wrap);
    let ext_seq = wrap.expect(0x30)?;
    let mut ext_rd = DerReader::new(ext_seq);
    let mut names = Vec::new();
    while !ext_rd.is_empty() {
        let extension = ext_rd.expect(0x30)?;
        let mut item = DerReader::new(extension);
        let oid = item.expect(0x06)?;
        let (mut value_tag, mut value) = item.read_tlv()?;
        if value_tag == 0x01 {
            // optional critical BOOLEAN
            let next = item.read_tlv()?;
            value_tag = next.0;
            value = next.1;
        }
        // id-ce-subjectAltName = 2.5.29.17 -> DER OID bytes 55 1D 11
        if value_tag == 0x04 && oid == [0x55, 0x1D, 0x11] {
            let mut inner = DerReader::new(value);
            let names_seq = inner.expect(0x30)?;
            let mut names_rd = DerReader::new(names_seq);
            while !names_rd.is_empty() {
                let (tag, raw) = names_rd.read_tlv()?;
                // GeneralName dNSName [2] IMPLICIT IA5String -> context primitive tag 0x82
                if tag == 0x82 {
                    names.push(String::from_utf8_lossy(raw).into_owned());
                }
            }
        }
    }
    Ok(names)
}

fn extract_common_name(subject: &[u8]) -> Option<String> {
    let mut rd = DerReader::new(subject);
    let mut cn = None;
    while !rd.is_empty() {
        let (tag, set) = rd.read_tlv().ok()?;
        if tag != 0x31 {
            continue;
        }
        let mut set_rd = DerReader::new(set);
        while !set_rd.is_empty() {
            let (attr_tag, attr) = set_rd.read_tlv().ok()?;
            if attr_tag != 0x30 {
                continue;
            }
            let mut attr_rd = DerReader::new(attr);
            let (oid_tag, oid) = attr_rd.read_tlv().ok()?;
            if oid_tag != 0x06 {
                continue;
            }
            let (value_tag, value) = attr_rd.read_tlv().ok()?;
            // id-at-commonName = 2.5.4.3 -> DER OID bytes 55 04 03
            if oid == [0x55, 0x04, 0x03] && matches!(value_tag, 0x0C | 0x13 | 0x16) {
                cn = Some(String::from_utf8_lossy(value).into_owned());
            }
        }
    }
    cn
}

fn parse_x509_time(tag: u8, raw: &[u8]) -> Result<DateTime<Utc>, ProvisioningError> {
    let text =
        std::str::from_utf8(raw).map_err(|_| cert_err("certificate time is not valid UTF-8"))?;
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    let (year, rest): (i32, &str) = match tag {
        0x17 => {
            if digits.len() < 12 {
                return Err(cert_err("invalid UTCTime in certificate"));
            }
            let yy: i32 = digits[0..2]
                .parse()
                .map_err(|_| cert_err("invalid UTCTime year"))?;
            let year = if yy >= 50 { 1900 + yy } else { 2000 + yy };
            (year, &digits[2..])
        }
        0x18 => {
            if digits.len() < 14 {
                return Err(cert_err("invalid GeneralizedTime in certificate"));
            }
            let yyyy: i32 = digits[0..4]
                .parse()
                .map_err(|_| cert_err("invalid GeneralizedTime year"))?;
            (yyyy, &digits[4..])
        }
        _ => return Err(cert_err("unsupported certificate time encoding")),
    };

    let month: u32 = rest[0..2]
        .parse()
        .map_err(|_| cert_err("invalid certificate month"))?;
    let day: u32 = rest[2..4]
        .parse()
        .map_err(|_| cert_err("invalid certificate day"))?;
    let hour: u32 = rest[4..6]
        .parse()
        .map_err(|_| cert_err("invalid certificate hour"))?;
    let minute: u32 = rest[6..8]
        .parse()
        .map_err(|_| cert_err("invalid certificate minute"))?;
    let second: u32 = rest[8..10]
        .parse()
        .map_err(|_| cert_err("invalid certificate second"))?;

    let date = NaiveDate::from_ymd_opt(year, month, day)
        .and_then(|d| d.and_hms_opt(hour, minute, second))
        .ok_or_else(|| cert_err("certificate time is out of range"))?;
    Ok(DateTime::<Utc>::from_naive_utc_and_offset(date, Utc))
}

struct DerReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> DerReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn is_empty(&self) -> bool {
        self.pos >= self.data.len()
    }

    fn read_tlv(&mut self) -> Result<(u8, &'a [u8]), ProvisioningError> {
        if self.pos >= self.data.len() {
            return Err(cert_err("unexpected end of DER data"));
        }
        let tag = self.data[self.pos];
        self.pos += 1;
        if self.pos >= self.data.len() {
            return Err(cert_err("truncated DER length"));
        }
        let len_byte = self.data[self.pos];
        self.pos += 1;
        let len = if len_byte & 0x80 == 0 {
            usize::from(len_byte)
        } else {
            let count = usize::from(len_byte & 0x7F);
            if count == 0 || count > 4 || self.pos + count > self.data.len() {
                return Err(cert_err("unsupported DER length encoding"));
            }
            let mut n: usize = 0;
            for _ in 0..count {
                n = (n << 8) | usize::from(self.data[self.pos]);
                self.pos += 1;
            }
            n
        };
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| cert_err("DER length overflow"))?;
        if end > self.data.len() {
            return Err(cert_err("DER element extends beyond input"));
        }
        let content = &self.data[self.pos..end];
        self.pos = end;
        Ok((tag, content))
    }

    fn expect(&mut self, expected_tag: u8) -> Result<&'a [u8], ProvisioningError> {
        let (tag, content) = self.read_tlv()?;
        if tag != expected_tag {
            return Err(cert_err(format!(
                "unexpected DER tag 0x{tag:02X} (expected 0x{expected_tag:02X})"
            )));
        }
        Ok(content)
    }
}

#[cfg(test)]
mod tests {
    use super::{inspect_live_certificate, parse_certificate_pem, CertificateInfo};
    use chrono::{Datelike, TimeZone, Utc};

    const VALID_CERT_PEM: &str = "-----BEGIN CERTIFICATE-----\nMIIBfTCCASOgAwIBAgIUXxOaV0Kw5XAqqTd/1d53kSNN5vAwCgYIKoZIzj0EAwIw\nHDEaMBgGA1UEAwwRUmVkIFVuaW9uIFRlc3QgQ0EwHhcNMjYxMjAxMDAwMDAwWhcN\nMjcwNjAxMDAwMDAwWjAgMR4wHAYDVQQDDBVzc2xtYXN0ZXIuZXhhbXBsZS5jb20w\nWTATBgcqhkjOPQIBBggqhkjOPQMBBwNCAATDyZR0FaFPX5QB4BdulQeoLAXF1EOT\nzfoxWPePpcvzySvReJVNKrDQbwZ3ebShYuT5IhGSijDkwdXbThL7TSWroz8wPTA7\nBgNVHREENDAyghVzc2xtYXN0ZXIuZXhhbXBsZS5jb22CGXd3dy5zc2xtYXN0ZXIu\nZXhhbXBsZS5jb20wCgYIKoZIzj0EAwIDSAAwRQIgIsEGbSu+09pTThVSjuhwcJQX\n4fN94YQysbE3+S4plKsCIQDJqwWm/tXi3lRWLY4IyV1oHBW7lAe2cURkPoqRbpAx\nXw==\n-----END CERTIFICATE-----\n";

    #[test]
    fn parses_validity_and_san_domains_from_pem() {
        let info: CertificateInfo = parse_certificate_pem(VALID_CERT_PEM).expect("parse cert");
        assert_eq!(
            info.not_before,
            Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap()
        );
        assert_eq!(
            info.not_after,
            Utc.with_ymd_and_hms(2027, 6, 1, 0, 0, 0).unwrap()
        );
        assert_eq!(info.not_after.year(), 2027);
        assert_eq!(
            info.covered_domains,
            vec![
                "sslmaster.example.com".to_string(),
                "www.sslmaster.example.com".to_string()
            ]
        );
    }

    #[test]
    fn rejects_malformed_pem_and_der() {
        assert!(parse_certificate_pem("not a certificate").is_err());
        assert!(parse_certificate_pem(
            "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----"
        )
        .is_err());
        assert!(parse_certificate_pem(
            "-----BEGIN CERTIFICATE-----\n!!!\n-----END CERTIFICATE-----"
        )
        .is_err());
    }

    #[test]
    fn inspects_live_directory_state() {
        let base = std::env::temp_dir().join(format!("ru-ssl-inspect-{}", uuid::Uuid::new_v4()));
        let live = base.join("live").join("sslmaster.example.com");
        std::fs::create_dir_all(&live).expect("mkdir");
        std::fs::write(live.join("fullchain.pem"), VALID_CERT_PEM).expect("write cert");

        let missing_key = inspect_live_certificate(&base, "sslmaster.example.com");
        assert!(missing_key.cert_file_present);
        assert!(!missing_key.key_file_present);
        assert!(missing_key.info.is_some());
        assert!(!missing_key.is_usable());

        std::fs::write(live.join("privkey.pem"), "dummy-key").expect("write key");
        let usable = inspect_live_certificate(&base, "sslmaster.example.com");
        assert!(usable.is_usable());

        let unknown = inspect_live_certificate(&base, "missing.example.com");
        assert!(!unknown.cert_file_present);
        assert!(!unknown.key_file_present);
        assert!(unknown.info.is_none());
        assert!(!unknown.is_usable());

        std::fs::write(live.join("fullchain.pem"), "garbage").expect("overwrite cert");
        let corrupt = inspect_live_certificate(&base, "sslmaster.example.com");
        assert!(corrupt.cert_file_present);
        assert!(corrupt.info.is_none());
        assert!(corrupt.parse_error.is_some());
        assert!(!corrupt.is_usable());

        let _ = std::fs::remove_dir_all(&base);
    }
}
