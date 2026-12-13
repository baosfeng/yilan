//! 文件名安全单测：穿越名、分隔符、控制字符、空名、截断保扩展名、重名序号。

use super::*;

#[test]
fn traversal_name_keeps_only_basename() {
    let name = sanitize("../../etc/passwd");
    assert_eq!(name, "passwd");
    assert!(!name.contains('/'));
    assert!(!name.contains(".."));
    assert!(!sanitize("..\\..\\Windows\\System32\\evil.exe").contains('\\'));
}

#[test]
fn windows_and_posix_separators_are_stripped() {
    assert_eq!(sanitize("a/b\\c.txt"), "c.txt");
    assert_eq!(sanitize("/tmp/照片.png"), "照片.png");
    assert_eq!(sanitize("dir/"), "dir");
}

#[test]
fn control_characters_are_removed() {
    assert_eq!(sanitize("a\u{0}b\u{1f}c\u{7f}.txt"), "abc.txt");
    assert_eq!(sanitize("\u{7f}\u{1f}"), UNNAMED);
}

#[test]
fn empty_and_dot_only_names_fall_back_to_unnamed() {
    assert_eq!(sanitize(""), UNNAMED);
    assert_eq!(sanitize("   "), UNNAMED);
    assert_eq!(sanitize("."), UNNAMED);
    assert_eq!(sanitize(".."), "_");
    assert_eq!(sanitize("a..b.txt"), "a_b.txt");
    assert_eq!(sanitize(".hidden"), ".hidden");
}

#[test]
fn long_name_is_cut_on_char_boundary_within_limit() {
    let long = "a".repeat(500);
    let name = sanitize(&long);
    assert_eq!(name.len(), MAX_NAME_BYTES);
    let chinese = format!("{}.txt", "中".repeat(100));
    let name = sanitize(&chinese);
    assert!(name.len() <= MAX_NAME_BYTES);
    assert!(name.ends_with(".txt"));
    assert!(std::str::from_utf8(name.as_bytes()).is_ok());
}

#[test]
fn truncation_preserves_multi_dot_extension() {
    let raw = format!("{}.tar.gz", "b".repeat(500));
    let name = sanitize(&raw);
    assert!(name.ends_with(".gz"), "{name}");
    assert!(name.len() <= MAX_NAME_BYTES);
    assert_eq!(take_bytes(&"中".repeat(3), 4), "中");
}

#[test]
fn unique_name_appends_parenthesised_index() {
    let taken = ["a.txt", "a (1).txt", "a (2).txt"];
    let free = unique_name("a.txt", |name| taken.contains(&name));
    assert_eq!(free, "a (3).txt");
    assert_eq!(unique_name("b.txt", |_| false), "b.txt");
    assert_eq!(unique_name("README", |name| name == "README"), "README (1)");
    assert_eq!(
        unique_name("a.tar.gz", |name| name == "a.tar.gz"),
        "a.tar (1).gz"
    );
}

#[test]
fn unique_name_reaches_ten_without_looping() {
    let mut taken: Vec<String> = vec!["x.bin".to_string()];
    for index in 1..10 {
        taken.push(format!("x ({index}).bin"));
    }
    assert_eq!(
        unique_name("x.bin", |name| taken.iter().any(|item| item == name)),
        "x (10).bin"
    );
}

#[test]
fn tiny_limit_keeps_extension_budget() {
    assert_eq!(sanitize_with_limit("abcdefgh.exe", 8), "abcd.exe");
    assert_eq!(sanitize_with_limit("abcdefgh.exe", 3), "abc");
    assert_eq!(
        sanitize_with_limit("报表.xlsx", MAX_NAME_BYTES),
        "报表.xlsx"
    );
}
