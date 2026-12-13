//! 协议层单测：路由、错误码、信封、报文与 query 解析。
//!
//! 由 `protocol.rs` 以 `#[path = "tests/protocol.rs"] mod tests;` 引入。

use super::*;

#[test]
fn routes_are_frozen_and_unique() {
    assert_eq!(Route::ALL.len(), 7);
    let mut paths: Vec<&str> = Route::ALL.iter().map(|route| route.path()).collect();
    paths.sort_unstable();
    paths.dedup();
    assert_eq!(paths.len(), 7);
    assert_eq!(Route::Info.path(), "/api/v1/info");
    assert_eq!(Route::OfferStatus.path(), "/api/v1/offer/status");
    assert_eq!(Route::Upload.method(), Method::Put);
    assert!(!Route::Scan.has_api_prefix());
    assert!(!Route::ScanUpload.has_api_prefix());
}

#[test]
fn request_line_parsing_strips_query() {
    let line = "PUT /api/v1/upload?session=s1&file=f1&offset=1024 HTTP/1.1";
    let parsed = parse_request_line(line).unwrap();
    assert_eq!(parsed.method, Method::Put);
    assert_eq!(parsed.route, Route::Upload);
    assert_eq!(parsed.query, "session=s1&file=f1&offset=1024");
    let upload = UploadQuery::from_query(&parsed.query).unwrap();
    assert_eq!(upload.session, "s1");
    assert_eq!(upload.file, "f1");
    assert_eq!(upload.offset, 1024);
}

#[test]
fn method_mismatch_is_unknown_route() {
    assert_eq!(
        parse_request_line("GET /api/v1/upload HTTP/1.1"),
        Err(ProtocolError::UnknownRoute("/api/v1/upload".to_string()))
    );
    assert!(parse_request_line("DELETE /api/v1/info HTTP/1.1").is_err());
    assert_eq!(
        Route::resolve(Method::Get, "/scan?t=abc"),
        Some(Route::Scan)
    );
}

#[test]
fn error_codes_match_contract() {
    let codes: Vec<u16> = ErrorCode::ALL.iter().map(|code| code.code()).collect();
    assert_eq!(
        codes,
        vec![0, 4000, 4001, 4002, 4003, 4004, 4005, 4006, 4007, 4008]
    );
    assert_eq!(ErrorCode::Denied.code(), 4006);
    assert_eq!(ErrorCode::ScanTooLarge.http_status(), 413);
    assert_eq!(ErrorCode::Unknown.http_status(), 404);
    assert_eq!(
        ErrorCode::from_code(4005),
        Some(ErrorCode::ChecksumMismatch)
    );
    assert_eq!(ErrorCode::from_code(9999), None);
}

#[test]
fn error_envelope_has_explicit_null_data() {
    let json = Envelope::<serde_json::Value>::error(ErrorCode::Denied).to_json();
    assert!(json.contains("\"code\":4006"));
    assert!(json.contains("\"data\":null"));
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed["data"], serde_json::Value::Null);
    assert!(Envelope::<serde_json::Value>::error(ErrorCode::Denied)
        .data
        .is_none());
}

#[test]
fn offer_json_matches_contract_example() {
    let raw = r#"{"senderDeviceId":"mac-3b1e","senderAlias":"bsfeng 的 MacBook Pro","sessionId":"s-1","pin":"4821","files":[{"fileId":"f1","name":"照片.jpg","size":4123456,"sha256":"ab12","mime":"image/jpeg"}]}"#;
    let request: OfferRequest = serde_json::from_str(raw).unwrap();
    assert_eq!(request.sender_device_id, "mac-3b1e");
    assert_eq!(request.files[0].file_id, "f1");
    assert_eq!(request.files[0].size, 4_123_456);
    let again: OfferRequest =
        serde_json::from_str(&serde_json::to_string(&request).unwrap()).unwrap();
    assert_eq!(again, request);
    let reply = OfferReply {
        session_id: "s-1".to_string(),
        token: Some("t".to_string()),
        state: OfferState::Approved,
        accepted: vec![AcceptedFile {
            file_id: "f1".to_string(),
            offset: 12,
        }],
        pairing_key: None,
    };
    let json = serde_json::to_string(&reply).unwrap();
    assert!(json.contains("\"sessionId\":\"s-1\""));
    assert!(json.contains("\"state\":\"approved\""));
    assert!(!json.contains("pairingKey"));
}

#[test]
fn query_percent_decoding_handles_utf8_and_plus() {
    let query = "t=abc&name=%E7%85%A7%E7%89%87+1.jpg";
    let parsed = ScanUploadQuery::from_query(query).unwrap();
    assert_eq!(parsed.token, "abc");
    assert_eq!(parsed.name, "照片 1.jpg");
    assert_eq!(percent_decode("%zz"), "%zz");
    assert_eq!(
        ScanUploadQuery::from_query("name=x").unwrap_err(),
        ProtocolError::MissingParam("t")
    );
    assert_eq!(
        UploadQuery::from_query("session=s&file=f&offset=x").unwrap_err(),
        ProtocolError::BadNumber("offset")
    );
}
