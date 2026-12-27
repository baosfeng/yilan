//! 贴图右键菜单的纯逻辑：条目、动作映射与快捷键提示（无 AppKit，可单测）。
//! 原型：`.open-design/redesign/src/views/snip/14-pin-menu.html`（以该视图为准）。

use yilan_core::snip::pin::clamp_pin_scale;
use yilan_core::snip::pin_image::{PinTransform, PIN_KEY_ZOOM_STEP};

/// 右键菜单可触发的动作；与 `pin_window.rs` 的真实动作一一对应。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PinMenuAction {
    /// M23 B11：⌘C 复制图像（写图像剪贴板）。
    CopyImage,
    /// M23 B11：⌘S 保存（复用现有保存路径 / 当前格式）。
    Save,
    /// ⌘⇧C：复制来源纯文本（与键盘同入口）。
    CopySource,
    /// 空格：进入贴图内再标注（复用覆盖层标注窗）。
    Edit,
    /// 切换鼠标穿透（右键菜单 / 键盘同口径；⌃⇧V 找回）。
    ToggleClickThrough,
    /// M24 D10：放大（`+`，与键盘同入口 ×1.2）。
    ZoomIn,
    /// M24 D10：缩小（`−`，与键盘同入口 ÷1.2）。
    ZoomOut,
    /// 透明度步数（每步 0.1；−1.0 / +1.0）。
    Alpha(f64),
    /// 中键同入口：重置缩放与透明度。
    Reset,
    /// M24 D10：恢复已关闭贴图（⌃⇧V，与热键同入口；无可恢复贴图时禁用）。
    RestorePin,
    /// 1–6 画面变换（旋转 90°/逆时针/水平镜像/垂直镜像/灰度/反色）。
    Transform(PinTransform),
    /// 同组贴图一起隐藏。
    HideGroup,
    /// 同组贴图一起关闭进恢复池。
    CloseGroup,
    /// 关闭贴图（进恢复池，可 ⌃⇧V 找回）。
    Close,
    /// M23 B11：⇧Esc 销毁贴图（不进恢复池）。
    Destroy,
}

impl PinMenuAction {
    /// NSMenuItem 的 tag（原生 target 回传后按 tag 还原动作）；固定编号，跨平台可单测。
    pub fn tag(self) -> isize {
        match self {
            Self::CopySource => 0,
            Self::Edit => 1,
            Self::ToggleClickThrough => 2,
            Self::Alpha(steps) if steps > 0.0 => 4,
            Self::Alpha(_) => 3,
            Self::Reset => 5,
            Self::Transform(PinTransform::RotateCw) => 6,
            Self::Transform(PinTransform::RotateCcw) => 7,
            Self::Transform(PinTransform::MirrorH) => 8,
            Self::Transform(PinTransform::MirrorV) => 9,
            Self::Transform(PinTransform::Grayscale) => 10,
            Self::Transform(PinTransform::Invert) => 11,
            Self::HideGroup => 12,
            Self::CloseGroup => 13,
            Self::Close => 14,
            Self::CopyImage => 15,
            Self::Save => 16,
            Self::Destroy => 17,
            Self::ZoomIn => 18,
            Self::ZoomOut => 19,
            Self::RestorePin => 20,
        }
    }
}

/// tag → 动作（与 `PinMenuAction::tag` 互逆）。
pub fn action_from_tag(tag: isize) -> Option<PinMenuAction> {
    Some(match tag {
        0 => PinMenuAction::CopySource,
        1 => PinMenuAction::Edit,
        2 => PinMenuAction::ToggleClickThrough,
        3 => PinMenuAction::Alpha(-1.0),
        4 => PinMenuAction::Alpha(1.0),
        5 => PinMenuAction::Reset,
        6 => PinMenuAction::Transform(PinTransform::RotateCw),
        7 => PinMenuAction::Transform(PinTransform::RotateCcw),
        8 => PinMenuAction::Transform(PinTransform::MirrorH),
        9 => PinMenuAction::Transform(PinTransform::MirrorV),
        10 => PinMenuAction::Transform(PinTransform::Grayscale),
        11 => PinMenuAction::Transform(PinTransform::Invert),
        12 => PinMenuAction::HideGroup,
        13 => PinMenuAction::CloseGroup,
        14 => PinMenuAction::Close,
        15 => PinMenuAction::CopyImage,
        16 => PinMenuAction::Save,
        17 => PinMenuAction::Destroy,
        18 => PinMenuAction::ZoomIn,
        19 => PinMenuAction::ZoomOut,
        20 => PinMenuAction::RestorePin,
        _ => return None,
    })
}

/// 一条可点击菜单项；`key`/修饰键用于 NSMenu 的原生快捷键展示。
#[derive(Clone, Debug, PartialEq)]
pub struct PinMenuItem {
    pub label: String,
    pub action: PinMenuAction,
    pub key: &'static str,
    pub command: bool,
    pub shift: bool,
    pub control: bool,
    pub enabled: bool,
}

/// 菜单行：禁用标题（头部信息 / 分组小标题）、可点项、分隔线。
#[derive(Clone, Debug, PartialEq)]
pub enum PinMenuRow {
    Header(String),
    Item(PinMenuItem),
    Separator,
}

/// 一次右键菜单的完整规格（原生层只负责把它画成 NSMenu）。
#[derive(Clone, Debug, PartialEq)]
pub struct PinMenuSpec {
    pub rows: Vec<PinMenuRow>,
}

fn item(
    label: &str,
    action: PinMenuAction,
    key: &'static str,
    command: bool,
    shift: bool,
    control: bool,
) -> PinMenuRow {
    PinMenuRow::Item(PinMenuItem {
        label: label.to_string(),
        action,
        key,
        command,
        shift,
        control,
        enabled: true,
    })
}

/// 生成右键菜单规格。
///
/// - 头部：`{类型} #{id} · {w} × {h} pt [· 分组 {group}]`（对应原型 `.pm-head`）。
/// - 穿透项文案随当前态切换：点击穿透 ↔ 找回穿透（原型脚本口径）。
/// - 分组段仅在贴图有分组时出现（无分组不显示「隐藏分组 / 关闭分组内全部贴图」）。
/// - 复制来源文本无来源文本时置灰（原型对图片贴图也给该项；真实贴图无来源时不可用）。
/// - M24 D10：放大 / 缩小 / 重置 / 恢复已关闭贴图为独立菜单项，禁用态跟随当前缩放与恢复池。
#[allow(clippy::too_many_arguments)]
pub fn build_menu(
    kind_label: &str,
    id: u64,
    width: u32,
    height: u32,
    group: Option<&str>,
    click_through: bool,
    has_source_text: bool,
    scale: f64,
    has_recoverable: bool,
) -> PinMenuSpec {
    let zoom_in_enabled = scale.is_finite() && clamp_pin_scale(scale * PIN_KEY_ZOOM_STEP) > scale;
    let zoom_out_enabled = scale.is_finite() && clamp_pin_scale(scale / PIN_KEY_ZOOM_STEP) < scale;
    let group = group.map(str::trim).filter(|value| !value.is_empty());
    let mut header = format!("{kind_label} #{id} · {width} × {height} pt");
    if let Some(name) = group {
        header.push_str(&format!(" · 分组 {name}"));
    }
    let mut rows = vec![
        PinMenuRow::Header(header),
        item(
            "复制图像",
            PinMenuAction::CopyImage,
            "c",
            true,
            false,
            false,
        ),
        item("保存…", PinMenuAction::Save, "s", true, false, false),
        PinMenuRow::Item(PinMenuItem {
            label: "复制来源文本".to_string(),
            action: PinMenuAction::CopySource,
            key: "c",
            command: true,
            shift: true,
            control: false,
            enabled: has_source_text,
        }),
        item("贴图再标注", PinMenuAction::Edit, " ", false, false, false),
        item(
            if click_through {
                "找回穿透"
            } else {
                "点击穿透"
            },
            PinMenuAction::ToggleClickThrough,
            "",
            false,
            false,
            false,
        ),
        PinMenuRow::Separator,
        PinMenuRow::Header("缩放与透明度".to_string()),
        PinMenuRow::Item(PinMenuItem {
            label: "放大".to_string(),
            action: PinMenuAction::ZoomIn,
            key: "+",
            command: false,
            shift: false,
            control: false,
            enabled: zoom_in_enabled,
        }),
        PinMenuRow::Item(PinMenuItem {
            label: "缩小".to_string(),
            action: PinMenuAction::ZoomOut,
            key: "-",
            command: false,
            shift: false,
            control: false,
            enabled: zoom_out_enabled,
        }),
        item(
            "透明度 −0.1",
            PinMenuAction::Alpha(-1.0),
            "-",
            false,
            false,
            true,
        ),
        item(
            "透明度 +0.1",
            PinMenuAction::Alpha(1.0),
            "+",
            false,
            false,
            true,
        ),
        // 原生 NSMenu 无法把「中键」显示为快捷键列，故写入标题（原型键列「中键」）。
        item(
            "重置缩放与透明度（中键）",
            PinMenuAction::Reset,
            "",
            false,
            false,
            false,
        ),
        PinMenuRow::Separator,
        PinMenuRow::Header("变换与滤镜".to_string()),
        item(
            "旋转 90° 顺时针",
            PinMenuAction::Transform(PinTransform::RotateCw),
            "1",
            false,
            false,
            false,
        ),
        item(
            "逆时针",
            PinMenuAction::Transform(PinTransform::RotateCcw),
            "2",
            false,
            false,
            false,
        ),
        item(
            "镜像 · 水平",
            PinMenuAction::Transform(PinTransform::MirrorH),
            "3",
            false,
            false,
            false,
        ),
        item(
            "垂直",
            PinMenuAction::Transform(PinTransform::MirrorV),
            "4",
            false,
            false,
            false,
        ),
        item(
            "滤镜 · 灰度",
            PinMenuAction::Transform(PinTransform::Grayscale),
            "5",
            false,
            false,
            false,
        ),
        item(
            "反色",
            PinMenuAction::Transform(PinTransform::Invert),
            "6",
            false,
            false,
            false,
        ),
        PinMenuRow::Separator,
    ];
    if let Some(name) = group {
        rows.push(PinMenuRow::Header(format!("分组 · {name}")));
        rows.push(item(
            "隐藏分组",
            PinMenuAction::HideGroup,
            "",
            false,
            false,
            false,
        ));
        rows.push(item(
            "关闭分组内全部贴图",
            PinMenuAction::CloseGroup,
            "",
            false,
            false,
            false,
        ));
    }
    rows.push(item(
        "关闭贴图（恢复池）",
        PinMenuAction::Close,
        "w",
        true,
        false,
        false,
    ));
    rows.push(item(
        "销毁贴图（不进恢复池）",
        PinMenuAction::Destroy,
        "\u{1b}",
        false,
        true,
        false,
    ));
    rows.push(PinMenuRow::Separator);
    // M24 D10：⌃⇧V 独立菜单项；恢复池为空时置灰。
    rows.push(PinMenuRow::Item(PinMenuItem {
        label: "恢复已关闭贴图".to_string(),
        action: PinMenuAction::RestorePin,
        key: "v",
        command: false,
        shift: true,
        control: true,
        enabled: has_recoverable,
    }));
    // 原生菜单没有 .pm-note 元素，用末尾禁用说明行展示完整键位口径（含中键与多键组合）。
    rows.push(PinMenuRow::Header(
        "⌘C 复制图像 · ⌘S 保存 · ⌘W/Esc 关闭 · ⇧Esc 销毁 · 空格 再标注 · ± 缩放 · ⌃± 透明度 · 中键 重置 · 1–6 变换 · ⌃⇧V 找回穿透"
            .to_string(),
    ));
    PinMenuSpec { rows }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item_rows(spec: &PinMenuSpec) -> Vec<&PinMenuItem> {
        spec.rows
            .iter()
            .filter_map(|row| match row {
                PinMenuRow::Item(item) => Some(item),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn grouped_menu_follows_prototype_14_and_tags_round_trip() {
        let spec = build_menu(
            "图片贴图",
            1,
            420,
            280,
            Some("设计参考"),
            false,
            true,
            1.0,
            true,
        );
        assert_eq!(
            spec.rows.first(),
            Some(&PinMenuRow::Header(
                "图片贴图 #1 · 420 × 280 pt · 分组 设计参考".to_string()
            ))
        );
        let rows = item_rows(&spec);
        let labels: Vec<&str> = rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(
            labels,
            vec![
                "复制图像",
                "保存…",
                "复制来源文本",
                "贴图再标注",
                "点击穿透",
                "放大",
                "缩小",
                "透明度 −0.1",
                "透明度 +0.1",
                "重置缩放与透明度（中键）",
                "旋转 90° 顺时针",
                "逆时针",
                "镜像 · 水平",
                "垂直",
                "滤镜 · 灰度",
                "反色",
                "隐藏分组",
                "关闭分组内全部贴图",
                "关闭贴图（恢复池）",
                "销毁贴图（不进恢复池）",
                "恢复已关闭贴图",
            ]
        );
        // 动作 → tag → 动作 一一还原（原生 NSMenuItem target 回传只依赖 tag）。
        for row in &rows {
            assert_eq!(
                action_from_tag(row.action.tag()),
                Some(row.action),
                "{}",
                row.label
            );
        }
        assert_eq!(rows[0].action, PinMenuAction::CopyImage);
        assert_eq!(rows[0].key, "c");
        assert!(rows[0].command && !rows[0].shift && rows[0].enabled);
        assert_eq!(rows[1].action, PinMenuAction::Save);
        assert_eq!(rows[1].key, "s");
        assert!(rows[1].command);
        assert_eq!(rows[2].key, "c");
        assert!(rows[2].command && rows[2].shift && rows[2].enabled);
        assert_eq!(rows[4].action, PinMenuAction::ToggleClickThrough);
        assert_eq!(rows[5].action, PinMenuAction::ZoomIn);
        assert_eq!(rows[5].key, "+");
        assert!(rows[5].enabled, "缩放 1.0 时可放大");
        assert_eq!(rows[6].action, PinMenuAction::ZoomOut);
        assert_eq!(rows[6].key, "-");
        assert!(rows[6].enabled, "缩放 1.0 时可缩小");
        assert_eq!(rows[7].action, PinMenuAction::Alpha(-1.0));
        assert!(rows[7].control);
        assert_eq!(rows[8].action, PinMenuAction::Alpha(1.0));
        assert_eq!(rows[9].action, PinMenuAction::Reset);
        assert_eq!(rows[9].label, "重置缩放与透明度（中键）");
        let close = rows
            .iter()
            .find(|row| row.action == PinMenuAction::Close)
            .expect("关闭贴图");
        assert!(close.command && close.key == "w");
        let destroy = rows
            .iter()
            .find(|row| row.action == PinMenuAction::Destroy)
            .expect("销毁贴图");
        assert!(destroy.shift && !destroy.command && destroy.key == "\u{1b}");
        let restore = rows
            .iter()
            .find(|row| row.action == PinMenuAction::RestorePin)
            .expect("恢复已关闭贴图");
        assert!(restore.shift && restore.control && !restore.command && restore.key == "v");
        assert!(restore.enabled, "有可恢复贴图时恢复项可用");
        assert_eq!(rows.last().unwrap().action, PinMenuAction::RestorePin);
        // 末尾禁用说明行覆盖全部键位提示。
        let note = match spec.rows.last() {
            Some(PinMenuRow::Header(text)) => text,
            other => panic!("expected note header, got {other:?}"),
        };
        for hint in [
            "⌘C", "⌘S", "⌘W/Esc", "⇧Esc", "空格", "±", "⌃±", "1–6", "⌃⇧V",
        ] {
            assert!(note.contains(hint), "缺少键位提示 {hint}");
        }
    }

    #[test]
    fn ungrouped_through_pin_omits_group_section_and_flips_through_label() {
        let spec = build_menu("颜色贴图", 2, 240, 150, None, true, false, 1.0, false);
        let rows = item_rows(&spec);
        let labels: Vec<&str> = rows.iter().map(|row| row.label.as_str()).collect();
        assert!(labels.contains(&"找回穿透"));
        assert!(!labels.contains(&"点击穿透"));
        assert!(!labels.contains(&"隐藏分组"));
        assert!(!labels.contains(&"关闭分组内全部贴图"));
        let copy_source = rows
            .iter()
            .find(|row| row.action == PinMenuAction::CopySource)
            .expect("复制来源文本");
        assert!(!copy_source.enabled, "无来源文本时复制来源应置灰");
        // 复制图像 / 保存 / 关闭始终可用。
        assert!(
            rows.iter()
                .find(|row| row.action == PinMenuAction::CopyImage)
                .unwrap()
                .enabled
        );
        assert!(
            rows.iter()
                .find(|row| row.action == PinMenuAction::Save)
                .unwrap()
                .enabled
        );
        assert!(rows.iter().any(|row| row.action == PinMenuAction::Close));
        let destroy = rows
            .iter()
            .find(|row| row.action == PinMenuAction::Destroy)
            .expect("销毁贴图");
        assert!(destroy.shift && destroy.key == "\u{1b}");
        let restore = rows
            .iter()
            .find(|row| row.action == PinMenuAction::RestorePin)
            .expect("恢复已关闭贴图");
        assert!(!restore.enabled, "无可恢复贴图时恢复项应置灰");
        assert_eq!(rows.last().unwrap().action, PinMenuAction::RestorePin);
        assert!(spec
            .rows
            .iter()
            .all(|row| !matches!(row, PinMenuRow::Header(text) if text.contains("分组"))));
    }

    #[test]
    fn unknown_tags_are_ignored() {
        assert_eq!(action_from_tag(-1), None);
        assert_eq!(action_from_tag(21), None);
        assert_eq!(action_from_tag(99), None);
        // M24 D10：新动作 tag 可往返。
        assert_eq!(action_from_tag(18), Some(PinMenuAction::ZoomIn));
        assert_eq!(action_from_tag(19), Some(PinMenuAction::ZoomOut));
        assert_eq!(action_from_tag(20), Some(PinMenuAction::RestorePin));
    }

    #[test]
    fn zoom_items_disable_at_scale_limits() {
        let maxed = build_menu("图片贴图", 1, 100, 100, None, false, false, 20.0, false);
        let rows = item_rows(&maxed);
        let zoom_in = rows
            .iter()
            .find(|row| row.action == PinMenuAction::ZoomIn)
            .unwrap();
        let zoom_out = rows
            .iter()
            .find(|row| row.action == PinMenuAction::ZoomOut)
            .unwrap();
        assert!(!zoom_in.enabled, "已到上限时放大禁用");
        assert!(zoom_out.enabled, "上限仍可缩小");

        let minned = build_menu("图片贴图", 1, 100, 100, None, false, false, 0.1, false);
        let rows = item_rows(&minned);
        let zoom_in = rows
            .iter()
            .find(|row| row.action == PinMenuAction::ZoomIn)
            .unwrap();
        let zoom_out = rows
            .iter()
            .find(|row| row.action == PinMenuAction::ZoomOut)
            .unwrap();
        assert!(zoom_in.enabled, "下限仍可放大");
        assert!(!zoom_out.enabled, "已到下限时缩小禁用");
    }
}
