//! Pure RFC 7578 `multipart/form-data` encoder for `SH2-313` report uploads.
//!
//! Zero network or async dependencies; fully offline unit-testable.

/// Encodes text fields and a single binary file part into an RFC 7578 `multipart/form-data` body.
///
/// Returns `(content_type_header, body_bytes)`.
#[must_use]
pub fn encode_multipart_form(
    boundary: &str,
    fields: &[(&str, &str)],
    file_field: &str,
    file_name: &str,
    file_content_type: &str,
    file_bytes: &[u8],
) -> (String, Vec<u8>) {
    let mut body = Vec::with_capacity(file_bytes.len() + 512);

    for &(name, value) in fields {
        body.extend_from_slice(b"--");
        body.extend_from_slice(boundary.as_bytes());
        body.extend_from_slice(b"\r\nContent-Disposition: form-data; name=\"");
        body.extend_from_slice(name.as_bytes());
        body.extend_from_slice(b"\"\r\n\r\n");
        body.extend_from_slice(value.as_bytes());
        body.extend_from_slice(b"\r\n");
    }

    body.extend_from_slice(b"--");
    body.extend_from_slice(boundary.as_bytes());
    body.extend_from_slice(b"\r\nContent-Disposition: form-data; name=\"");
    body.extend_from_slice(file_field.as_bytes());
    body.extend_from_slice(b"\"; filename=\"");
    body.extend_from_slice(file_name.as_bytes());
    body.extend_from_slice(b"\"\r\nContent-Type: ");
    body.extend_from_slice(file_content_type.as_bytes());
    body.extend_from_slice(b"\r\n\r\n");
    body.extend_from_slice(file_bytes);
    body.extend_from_slice(b"\r\n--");
    body.extend_from_slice(boundary.as_bytes());
    body.extend_from_slice(b"--\r\n");

    let content_type = format!("multipart/form-data; boundary={boundary}");
    (content_type, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_rfc7578_multipart_body() {
        let (ct, body) = encode_multipart_form(
            "SH2Bound",
            &[("report_type", "playtest_note"), ("category", "rendering")],
            "bundle_enc",
            "bundle.enc",
            "application/octet-stream",
            b"CIPHERTEXT",
        );
        assert_eq!(ct, "multipart/form-data; boundary=SH2Bound");
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains("name=\"report_type\"\r\n\r\nplaytest_note\r\n"));
        assert!(text.contains("name=\"bundle_enc\"; filename=\"bundle.enc\""));
        assert!(text.contains("CIPHERTEXT\r\n--SH2Bound--\r\n"));
    }
}
