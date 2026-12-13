//! 截图几何：全局 CG 点坐标 ↔ 覆盖层本地点坐标、AppKit 翻转、选区归一与像素裁剪。
//!
//! 口径冻结自 M6 契约 §3：标注只存本地点；缩放只能由「捕获图像素 ÷ 屏幕点」推出，
//! 裁剪先与本屏 frame 求交、再 `integral`、再夹到图内。

/// 选区成立最小边长（pt）。
pub const MIN_SELECTION_SIDE: f64 = 1.0;
/// 标注退化阈值（pt）。
pub const DEGENERATE_SIDE: f64 = 2.0;
/// 八向锚点命中半径（pt）。
pub const HANDLE_ANCHOR: f64 = 8.0;
/// 最短边小于该值时只画边框、不画锚点（锚点仍可命中）。
pub const SMALL_SELECTION_SIDE: f64 = 40.0;

const EPS: f64 = 1e-9;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn distance(self, other: Self) -> f64 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        (dx * dx + dy * dy).sqrt()
    }

    pub fn offset(self, dx: f64, dy: f64) -> Self {
        Self::new(self.x + dx, self.y + dy)
    }

    pub fn round(self) -> Self {
        Self::new(self.x.round(), self.y.round())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub w: f64,
    pub h: f64,
}

impl Size {
    pub const fn new(w: f64, h: f64) -> Self {
        Self { w, h }
    }

    pub fn from_pixels(w: u32, h: u32) -> Self {
        Self::new(f64::from(w), f64::from(h))
    }

    pub fn is_empty(self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }
}

/// 矩形的一条边（方向键语义：⌘ 外扩 / ⇧ 内缩作用在这一条边上）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

/// 左上原点的矩形（全局 CG 坐标或本地点坐标，语义由调用方决定）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    /// 任意两角归一成正矩形，不施加最小边。
    pub fn between(a: Point, b: Point) -> Self {
        Self::new(
            a.x.min(b.x),
            a.y.min(b.y),
            (b.x - a.x).abs(),
            (b.y - a.y).abs(),
        )
    }

    /// 拖拽选区：任意两点 → 正矩形，且边长至少 1pt。
    pub fn drag(a: Point, b: Point) -> Self {
        Self::between(a, b).at_least(MIN_SELECTION_SIDE)
    }

    pub fn at_least(self, min: f64) -> Self {
        Self::new(self.x, self.y, self.w.max(min), self.h.max(min))
    }

    pub fn min_x(self) -> f64 {
        self.x
    }

    pub fn max_x(self) -> f64 {
        self.x + self.w
    }

    pub fn min_y(self) -> f64 {
        self.y
    }

    pub fn max_y(self) -> f64 {
        self.y + self.h
    }

    pub fn origin(self) -> Point {
        Point::new(self.x, self.y)
    }

    pub fn size(self) -> Size {
        Size::new(self.w, self.h)
    }

    pub fn center(self) -> Point {
        Point::new(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    pub fn area(self) -> f64 {
        if self.w <= 0.0 || self.h <= 0.0 {
            0.0
        } else {
            self.w * self.h
        }
    }

    pub fn is_empty(self) -> bool {
        self.w <= EPS || self.h <= EPS
    }

    pub fn contains(self, p: Point) -> bool {
        p.x >= self.min_x() && p.x <= self.max_x() && p.y >= self.min_y() && p.y <= self.max_y()
    }

    pub fn translated(self, dx: f64, dy: f64) -> Self {
        Self::new(self.x + dx, self.y + dy, self.w, self.h)
    }

    pub fn inset(self, d: f64) -> Self {
        Self::new(
            self.x + d,
            self.y + d,
            (self.w - 2.0 * d).max(0.0),
            (self.h - 2.0 * d).max(0.0),
        )
    }

    /// 与另一矩形求交；空交返回 `None`（跨屏只取交叠部分靠它）。
    pub fn intersection(self, other: Self) -> Option<Self> {
        let x0 = self.min_x().max(other.min_x());
        let y0 = self.min_y().max(other.min_y());
        let x1 = self.max_x().min(other.max_x());
        let y1 = self.max_y().min(other.max_y());
        if x1 - x0 <= EPS || y1 - y0 <= EPS {
            None
        } else {
            Some(Self::new(x0, y0, x1 - x0, y1 - y0))
        }
    }

    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        let x0 = self.min_x().min(other.min_x());
        let y0 = self.min_y().min(other.min_y());
        let x1 = self.max_x().max(other.max_x());
        let y1 = self.max_y().max(other.max_y());
        Self::new(x0, y0, x1 - x0, y1 - y0)
    }

    /// CGRectIntegral：原点向下取整、右下向上取整。
    pub fn integral(self) -> Self {
        let left = self.min_x().floor();
        let top = self.min_y().floor();
        let right = self.max_x().ceil();
        let bottom = self.max_y().ceil();
        Self::new(left, top, right - left, bottom - top)
    }

    pub fn scaled(self, sx: f64, sy: f64) -> Self {
        Self::new(self.x * sx, self.y * sy, self.w * sx, self.h * sy)
    }

    /// AppKit（左下原点）→ CG（左上原点）：`y_cg = primary_h - y_appkit - h`。
    pub fn appkit_to_cg(self, primary_height: f64) -> Self {
        Self::new(self.x, primary_height - self.y - self.h, self.w, self.h)
    }

    /// CG → AppKit：同一式子（翻转是对合）。
    pub fn cg_to_appkit(self, primary_height: f64) -> Self {
        self.appkit_to_cg(primary_height)
    }
}

/// AppKit y（左下原点）→ CG y（左上原点）。
pub fn appkit_to_cg_y(y_appkit: f64, height: f64, primary_height: f64) -> f64 {
    primary_height - y_appkit - height
}

/// CG y → AppKit y；与 [`appkit_to_cg_y`] 互为反函数。
pub fn cg_to_appkit_y(y_cg: f64, height: f64, primary_height: f64) -> f64 {
    primary_height - y_cg - height
}

/// 本地点 → 像素：`p * scale`。
pub fn point_to_pixel(p: Point, scale: f64) -> Point {
    Point::new(p.x * scale, p.y * scale)
}

/// 像素 → 本地点：`p / scale`；`scale <= 0` 时退化为 0。
pub fn pixel_to_point(p: Point, scale: f64) -> Point {
    if scale <= 0.0 {
        Point::new(0.0, 0.0)
    } else {
        Point::new(p.x / scale, p.y / scale)
    }
}

/// 标注合成：先减选区左上角，再乘缩放比（契约 §3 第 5 条，两步缺一偏）。
pub fn compose_point(point: Point, selection_origin: Point, scale: f64) -> Point {
    Point::new(
        (point.x - selection_origin.x) * scale,
        (point.y - selection_origin.y) * scale,
    )
}

/// 一块屏幕的几何：点尺寸与像素尺寸分开给，缩放比由两者推出。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayGeometry {
    pub id: u32,
    /// 全局 CG 点坐标（左上原点，副屏可为负）。
    pub point_frame: Rect,
    /// 屏幕点尺寸（= point_frame 的 size；单独留字段便于覆盖层自绘）。
    pub point_size: Size,
    /// 捕获图像素尺寸。
    pub pixel_size: Size,
}

impl DisplayGeometry {
    pub fn new(id: u32, point_frame: Rect, pixel_size: Size) -> Self {
        Self {
            id,
            point_frame,
            point_size: point_frame.size(),
            pixel_size,
        }
    }

    /// 像素 ÷ 点；任一侧非正时退回 1.0（不拿 `CGDisplayPixelsWide` 兜底）。
    pub fn scale(&self) -> f64 {
        if self.point_size.w > 0.0 && self.pixel_size.w > 0.0 {
            self.pixel_size.w / self.point_size.w
        } else {
            1.0
        }
    }

    pub fn scale_y(&self) -> f64 {
        if self.point_size.h > 0.0 && self.pixel_size.h > 0.0 {
            self.pixel_size.h / self.point_size.h
        } else {
            1.0
        }
    }

    /// 按**实际捕获图**推出的缩放比：image ÷ point。
    pub fn image_scale(&self, image: Size) -> (f64, f64) {
        let sx = if self.point_size.w > 0.0 {
            image.w / self.point_size.w
        } else {
            1.0
        };
        let sy = if self.point_size.h > 0.0 {
            image.h / self.point_size.h
        } else {
            1.0
        };
        (sx, sy)
    }

    /// 全局选区 → 本屏本地点（不裁剪）。
    pub fn localize(&self, global: Rect) -> Rect {
        global.translated(-self.point_frame.x, -self.point_frame.y)
    }

    /// 本地点 → 全局选区。
    pub fn to_global(&self, local: Rect) -> Rect {
        local.translated(self.point_frame.x, self.point_frame.y)
    }

    pub fn contains_point(&self, p: Point) -> bool {
        self.point_frame.contains(p)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// 全局选区 → 该屏捕获图上的裁剪像素矩形。
///
/// 先与本屏 frame 求交（跨屏只取交叠），再乘 `image / point`，再 `integral`，再夹到图内；
/// 取整后不足 1px 返回 `None`（契约 §3 第 7 条）。
pub fn to_pixel(selection: Rect, display: &DisplayGeometry, image: Size) -> Option<PixelRect> {
    if image.is_empty() || display.point_size.is_empty() {
        return None;
    }
    let clipped = selection.intersection(display.point_frame)?;
    let (sx, sy) = display.image_scale(image);
    let local = display.localize(clipped);
    let px = local.scaled(sx, sy).integral();

    let x0 = px.min_x().max(0.0).min(image.w);
    let y0 = px.min_y().max(0.0).min(image.h);
    let x1 = px.max_x().min(image.w);
    let y1 = px.max_y().min(image.h);
    if x1 - x0 < 1.0 || y1 - y0 < 1.0 {
        return None;
    }
    Some(PixelRect {
        x: x0 as u32,
        y: y0 as u32,
        w: (x1 - x0) as u32,
        h: (y1 - y0) as u32,
    })
}

/// 一次多屏归属判定的结果。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Assignment {
    pub index: usize,
    pub display_id: u32,
    /// 全局选区换算到该屏后的本地点矩形。
    pub local: Rect,
    /// 与该屏的交叠面积 ÷ 选区面积（1.0 = 完全落在屏内）。
    pub coverage: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AssignError {
    NoDisplays,
    EmptySelection,
    NoOverlap,
    /// 一期只做单屏：选区越出主屏。
    CrossDisplay {
        display_id: u32,
        coverage: f64,
    },
}

impl AssignError {
    pub fn message(self) -> String {
        match self {
            Self::NoDisplays => "没有可用屏幕".to_string(),
            Self::EmptySelection => "选区为空".to_string(),
            Self::NoOverlap => "选区不与任何屏幕相交".to_string(),
            Self::CrossDisplay {
                display_id,
                coverage,
            } => format!("选区跨屏（屏 {display_id} 覆盖 {:.0}%）", coverage * 100.0),
        }
    }
}

/// 与某屏的交叠面积。
pub fn overlap_area(selection: Rect, display: &DisplayGeometry) -> f64 {
    selection
        .intersection(display.point_frame)
        .map_or(0.0, Rect::area)
}

/// 主屏 = 重叠面积最大者；并列取列表靠前者，无交叠返回 `None`。
pub fn primary_display(displays: &[DisplayGeometry], selection: Rect) -> Option<Assignment> {
    let area = selection.area();
    if area <= 0.0 {
        return None;
    }
    let mut best: Option<(usize, f64)> = None;
    for (index, display) in displays.iter().enumerate() {
        let overlap = overlap_area(selection, display);
        if overlap <= 0.0 {
            continue;
        }
        let better = match best {
            None => true,
            Some((_, current)) => overlap > current,
        };
        if better {
            best = Some((index, overlap));
        }
    }
    let (index, overlap) = best?;
    let display = &displays[index];
    Some(Assignment {
        index,
        display_id: display.id,
        local: display.localize(selection),
        coverage: overlap / area,
    })
}

/// 单屏归属：主屏覆盖不足 100% 即判跨屏并拒绝（契约允许一期只做单屏）。
pub fn assign_single(
    displays: &[DisplayGeometry],
    selection: Rect,
) -> Result<Assignment, AssignError> {
    if displays.is_empty() {
        return Err(AssignError::NoDisplays);
    }
    if selection.area() <= 0.0 {
        return Err(AssignError::EmptySelection);
    }
    let assignment = primary_display(displays, selection).ok_or(AssignError::NoOverlap)?;
    if assignment.coverage < 1.0 - 1e-6 {
        return Err(AssignError::CrossDisplay {
            display_id: assignment.display_id,
            coverage: assignment.coverage,
        });
    }
    Ok(assignment)
}

#[cfg(test)]
#[path = "tests/geometry.rs"]
mod tests;
