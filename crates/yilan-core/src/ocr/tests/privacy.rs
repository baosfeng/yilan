//! 隐私候选单测：四类白名单的正例 / 反例，重点挡「普通数字被误判」。

use super::super::{NormRect, PixelRect, TextBlock};
use crate::ocr::privacy::{counts, detect, Candidate, Category};

fn block(text: &str) -> TextBlock {
    TextBlock {
        text: text.to_string(),
        confidence: 0.9,
        bbox: NormRect::new(0.0, 0.5, 0.5, 0.1),
        pixel: PixelRect {
            x: 0,
            y: 100,
            w: 500,
            h: 20,
        },
        line: 0,
    }
}

fn detect_text(text: &str) -> Vec<Candidate> {
    detect(&[block(text)])
}

#[test]
fn phone_hits_plain_and_separated_forms() {
    for text in [
        "联系电话：13800138000",
        "手机 138-0013-8000",
        "手机 138 0013 8000",
        "13800138000",
    ] {
        let candidates = detect_text(text);
        assert_eq!(candidates.len(), 1, "{text} 应命中手机号");
        assert_eq!(candidates[0].category, Category::Phone);
        assert!(candidates[0].text.contains("138"), "{text}");
    }
}

#[test]
fn phone_rejects_ordinary_numbers() {
    for text in [
        "订单号 138001380001", // 12 位，手机号只是前缀
        "1380013800",          // 10 位
        "23800138000",         // 首位不是 1
        "12800138000",         // 第二位不在 3-9
        "版本 1.13.2",
        "2026-12-16 20:53",
        "¥1,299.00",
        "1024x768",
    ] {
        let candidates = detect_text(text);
        assert!(candidates.is_empty(), "{text} 不该命中：{candidates:?}");
    }
}

#[test]
fn email_hits_and_requires_tld() {
    let candidates = detect_text("邮箱 zhang.san+yilan@example.co.uk 已注册");
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].category, Category::Email);
    assert_eq!(candidates[0].text, "zhang.san+yilan@example.co.uk");

    for text in [
        "联系 a@b",
        "support at example.com",
        "@example.com",
        "v1.13.2",
    ] {
        assert!(detect_text(text).is_empty(), "{text} 不该命中邮箱");
    }
}

#[test]
fn id_card_needs_valid_checksum() {
    // 11010519491231002X 是校验位正确的标准样例。
    let candidates = detect_text("身份证 11010519491231002X");
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].category, Category::IdCard);

    for text in [
        "110105194912310021", // 校验位错
        "123456789012345678", // 月日段非法
        "11010519491231002",  // 17 位
        "202612162053000000", // 纯数字串，月份段非法
    ] {
        assert!(detect_text(text).is_empty(), "{text} 不该命中身份证");
    }
}

#[test]
fn bank_card_needs_luhn_and_length() {
    for text in ["4111111111111111", "卡号 4111 1111 1111 1111"] {
        let candidates = detect_text(text);
        assert_eq!(candidates.len(), 1, "{text} 应命中银行卡");
        assert_eq!(candidates[0].category, Category::BankCard);
    }

    for text in [
        "1234567890123456",     // 16 位但 Luhn 不通过
        "411111111111111",      // 15 位
        "41111111111111112222", // 20 位
    ] {
        assert!(detect_text(text).is_empty(), "{text} 不该命中银行卡");
    }
}

#[test]
fn candidates_are_deduped_and_keep_block_geometry() {
    let blocks = vec![block("13800138000 与 13800138000")];
    let candidates = detect(&blocks);
    assert_eq!(candidates.len(), 1, "同块同文本只留一条");
    assert_eq!(candidates[0].block_index, 0);
    assert_eq!(candidates[0].pixel, blocks[0].pixel);
    assert_eq!(candidates[0].bbox, blocks[0].bbox);
}

#[test]
fn counts_cover_every_category() {
    let blocks = vec![
        block("电话 13800138000"),
        block("邮箱 zhang.san@example.com"),
        block("身份证 11010519491231002X"),
        block("卡号 4111111111111111"),
        block("普通文字，没有敏感信息"),
    ];
    let candidates = detect(&blocks);
    let counts = counts(&candidates);
    assert_eq!(counts.total(), 4);
    assert_eq!(
        (counts.phone, counts.email, counts.id_card, counts.bank_card),
        (1, 1, 1, 1)
    );
    assert_eq!(candidates.len(), 4);
    // 结果按块序排列。
    let block_order: Vec<usize> = candidates.iter().map(|c| c.block_index).collect();
    assert_eq!(block_order, [0, 1, 2, 3]);
}

#[test]
fn category_names_are_stable_for_json() {
    let names: Vec<&str> = Category::ALL.iter().map(|c| c.as_str()).collect();
    assert_eq!(names, ["phone", "email", "id_card", "bank_card"]);

    let json = serde_json::to_string(&Category::IdCard).unwrap();
    assert_eq!(json, "\"id_card\"");
}

#[test]
fn plain_text_produces_nothing() {
    let blocks = vec![block("一览 Yilan · 菜单栏工作台 v0.1.0")];
    assert!(detect(&blocks).is_empty());
    assert!(counts(&[]).total() == 0);
}

#[test]
fn phone_not_matched_inside_id_card_number() {
    // 身份证号里含 11 位看似手机号的片段，但前面紧邻数字，必须不算。
    let candidates = detect_text("身份证：11010519491231002X");
    assert_eq!(candidates.len(), 1, "{candidates:?}");
    assert_eq!(candidates[0].category, Category::IdCard);
}
