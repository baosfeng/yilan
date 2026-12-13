//! 发现报文单测：黄金报文、版本兼容、未知字段、最小 discover、应答冷却。

use super::*;

const GOLDEN: &str = r#"{"v":1,"type":"announce","deviceId":"mac-3b1e","alias":"bsfeng 的 MacBook Pro",
 "deviceType":"mac","port":53319,"proto":"http","caps":["send","recv"],
 "appVersion":"1.0.0","ts":1760000000}"#;

#[test]
fn announce_golden_json_decodes_to_frozen_fields() {
    let message = decode(GOLDEN.as_bytes()).unwrap();
    assert_eq!(message.v, 1);
    assert_eq!(message.kind, DiscoveryKind::Announce);
    assert_eq!(message.device_id, "mac-3b1e");
    assert_eq!(message.device_type, "mac");
    assert_eq!(message.port, 53319);
    assert_eq!(message.caps, vec![Cap::Send, Cap::Recv]);
    assert_eq!(message.app_version, "1.0.0");
    assert_eq!(message.ts, 1_760_000_000);
    let encoded = message.encode();
    for key in [
        "\"type\"",
        "\"deviceId\"",
        "\"deviceType\"",
        "\"appVersion\"",
    ] {
        assert!(encoded.contains(key), "缺字段 {key}: {encoded}");
    }
    assert_eq!(decode(encoded.as_bytes()).unwrap(), message);
}

#[test]
fn unknown_fields_are_ignored_and_missing_optional_fields_default() {
    let raw = r#"{"v":1,"type":"announce","deviceId":"x","extra":{"nested":1},"caps":["send","teleport"]}"#;
    let message = decode(raw.as_bytes()).unwrap();
    assert_eq!(message.device_id, "x");
    assert_eq!(message.caps, vec![Cap::Send]);
    assert_eq!(message.proto, "http");
    assert_eq!(message.port, 0);
    assert_eq!(message.alias, "");
}

#[test]
fn version_out_of_range_is_rejected() {
    assert_eq!(
        decode(b"{\"v\":0,\"type\":\"announce\"}"),
        Err(MessageError::UnsupportedVersion(0))
    );
    assert_eq!(
        decode(b"{\"v\":2,\"type\":\"announce\"}"),
        Err(MessageError::UnsupportedVersion(2))
    );
    assert_eq!(
        decode(b"{\"type\":\"announce\"}"),
        Err(MessageError::MissingVersion)
    );
}

#[test]
fn kind_is_the_only_mandatory_semantic_field() {
    assert_eq!(decode(b"{\"v\":1}"), Err(MessageError::MissingKind));
    assert_eq!(
        decode(b"{\"v\":1,\"type\":\"shout\"}"),
        Err(MessageError::InvalidKind("shout".to_string()))
    );
    assert!(matches!(
        decode(b"not json"),
        Err(MessageError::Malformed(_))
    ));
    assert_eq!(decode(b"[]"), Err(MessageError::NotObject));
}

#[test]
fn discover_may_carry_only_version_and_type() {
    let message = decode(b"{\"v\":1,\"type\":\"discover\"}").unwrap();
    assert_eq!(message.kind, DiscoveryKind::Discover);
    assert!(message.is_minimal_discover());
    assert_eq!(message.port, 0);
    let encoded = message.encode();
    assert_eq!(decode(encoded.as_bytes()).unwrap(), message);
    let offer = DiscoveryMessage {
        kind: DiscoveryKind::Offer,
        ..message
    };
    assert!(offer.encode().contains("\"type\":\"offer\""));
}

#[test]
fn discover_reply_cooldown_is_two_seconds() {
    assert!(reply_allowed(None, 1_000));
    assert!(!reply_allowed(Some(1_000), 1_000));
    assert!(!reply_allowed(Some(1_000), 2_999));
    assert!(reply_allowed(Some(1_000), 3_000));
}
