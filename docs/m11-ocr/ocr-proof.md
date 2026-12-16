# M11.1 / M11.2 引擎侧验收 · OCR 与隐私打码候选

> 日期 2026-12-16 · 真机 macOS 27.2.1 (26B131) · 范围：`yilan-platform::ocr`（Vision 引擎）、`yilan-core::ocr`（契约 / 坐标 / 隐私候选）
> 不含覆盖层 UI 与 `⌘O` 接线（后续任务）；本轮不 commit。

## 1 结论

| 验收项 | 结果 | 证据 |
|---|---|---|
| 文本抽样准确率 ≥ 90% | **通过**：字符级 95.38%（原样）/ 99.14%（NFKC + 去空白），8 行中 5 行逐字一致 | §4 原始 JSON、§5 逐行对照 |
| 隐私候选命中 | **通过**：4/4（手机号 / 邮箱 / 身份证 / 银行卡） | §6 |
| 普通数字误伤 | **通过**：干扰行（版本号 / 分辨率 / 金额 / 日期 / 订单号）0 候选 | §6 |
| 边界不 panic | **通过**：纯色图、随机噪声图、1×1 图 → 空列表；0 字节文件、非图片 → 明确错误 | §7 |
| 非 macOS 分支 | **通过**：`unsupported` 桩在 macOS 上也参与编译并由单测断言 `Err(Unsupported)` | `ocr::tests::unsupported_stub_reports_error_instead_of_panicking` |
| CLI 端到端 | **通过**：`--cli ocr <png> --json` exit 0（8 块）；`--cli ocr --privacy <png> --json` exit 0（4 候选，1/1/1/1）；缺文件 exit 1；缺路径 exit 2 | §2 |
| 依赖增量 | `Cargo.lock` **+13 行**（仅新增 `objc2-vision 0.3.2` 一个包 + core 的 `regex` 边）；独立 target 冷编译 **26.45s**，仓内热依赖补 1 个 crate **5.64s** | §8 |

## 2 复现命令

端到端 CLI（真机实测，`target/debug/yilan-desktop`）：

```bash
# 1) 识别：exit 0，8 个文本块
target/debug/yilan-desktop --cli ocr /tmp/m11-ocr-sample.png --json
#
# 2) 隐私打码候选：exit 0，candidate_count = 4，counts = 1/1/1/1
target/debug/yilan-desktop --cli ocr --privacy /tmp/m11-ocr-sample.png --json
#
# 3) 文件不存在：exit 1
target/debug/yilan-desktop --cli ocr /tmp/nope.png --json
#   yilan: 读取图片失败：/tmp/nope.png：No such file or directory (os error 2)
#
# 4) 缺路径：exit 2
target/debug/yilan-desktop --cli ocr
#   yilan: ocr 缺少图片路径
#   用法：yilan-desktop --cli ocr [--privacy] <png>
```

引擎单测（含纯色 / 噪声 / 1×1 / 错误分支）：

```bash
cargo test -p yilan-platform ocr
cargo test -p yilan-core ocr
cargo test -p yilan-desktop --lib cli::tests::ocr
```

> 同一张图也可以走平台层测试钩子（`YILAN_OCR_PNG=... cargo test -p yilan-platform ocr_selftest -- --ignored --nocapture`），
> 它与 CLI 走同一条 `recognize_png` 路径；§4 的原始 JSON 即该钩子输出。

## 3 样本

- 图：`docs/m11-ocr/sample.png`，2800×1520（Chrome headless，`--force-device-scale-factor=2`）
- 源：`docs/m11-ocr/sample.html`
- 内容 8 行：中英标题与正文 + 手机号 / 邮箱 / 身份证 / 银行卡 + 一行普通数字干扰项

生成命令：

```bash
'/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' --headless=new --disable-gpu \
  --hide-scrollbars --force-device-scale-factor=2 --window-size=1400,760 \
  --default-background-color=ffffffff --screenshot=sample.png file://$PWD/sample.html
```

## 4 原始 JSON（未加工）

```json
{
  "width": 2800,
  "height": 1520,
  "blocks": [
    {
      "text": "一览 Yilan•OCR 真机验收",
      "confidence": 0.5,
      "bbox": {
        "x": 0.04069767587366113,
        "y": 0.8822368429762124,
        "w": 0.315406973702567,
        "h": 0.045570644579435604
      },
      "pixel": {
        "x": 114,
        "y": 110,
        "w": 883,
        "h": 69
      },
      "line": 0
    },
    {
      "text": "截图识别文字全部在本机完成，不上传到任何服务器。",
      "confidence": 1.0,
      "bbox": {
        "x": 0.04069767281919444,
        "y": 0.7940789467725228,
        "w": 0.37209302629743296,
        "h": 0.03749999999999998
      },
      "pixel": {
        "x": 114,
        "y": 256,
        "w": 1042,
        "h": 57
      },
      "line": 1
    },
    {
      "text": "Local text recognition via Apple Vision, accurate level.",
      "confidence": 0.5,
      "bbox": {
        "x": 0.037499992523287264,
        "y": 0.7401315790928653,
        "w": 0.3833333478655134,
        "h": 0.03881578947368425
      },
      "pixel": {
        "x": 105,
        "y": 336,
        "w": 1073,
        "h": 59
      },
      "line": 2
    },
    {
      "text": "手机号：13800138000",
      "confidence": 1.0,
      "bbox": {
        "x": 0.040697676028918904,
        "y": 0.689839572027633,
        "w": 0.1598837171282087,
        "h": 0.0294117651487652
      },
      "pixel": {
        "x": 114,
        "y": 427,
        "w": 448,
        "h": 44
      },
      "line": 3
    },
    {
      "text": "邮稍：zhang.san@example.com",
      "confidence": 0.5,
      "bbox": {
        "x": 0.03913115294574622,
        "y": 0.6285148346114063,
        "w": 0.23132082257952008,
        "h": 0.03510119413074697
      },
      "pixel": {
        "x": 110,
        "y": 511,
        "w": 647,
        "h": 54
      },
      "line": 4
    },
    {
      "text": "身份证：11010519491231002X",
      "confidence": 1.0,
      "bbox": {
        "x": 0.04069767759340611,
        "y": 0.5802139035743952,
        "w": 0.21511627197265623,
        "h": 0.029654517926667845
      },
      "pixel": {
        "x": 114,
        "y": 593,
        "w": 602,
        "h": 45
      },
      "line": 5
    },
    {
      "text": "银行卡：4111 1111 1111 1111",
      "confidence": 0.5,
      "bbox": {
        "x": 0.039244184453613745,
        "y": 0.5240641709134128,
        "w": 0.18459302629743304,
        "h": 0.02941176514876509
      },
      "pixel": {
        "x": 110,
        "y": 679,
        "w": 517,
        "h": 44
      },
      "line": 6
    },
    {
      "text": "干扰项：版本 v1.13.2 ｜ 分辨率1024x768 |金额 ￥1,299.00 |日期 2026-12-16 |订单 20261216001",
      "confidence": 0.3,
      "bbox": {
        "x": 0.03924420916236248,
        "y": 0.46513157956987927,
        "w": 0.7398255266462054,
        "h": 0.040216014259739974
      },
      "pixel": {
        "x": 110,
        "y": 752,
        "w": 2071,
        "h": 61
      },
      "line": 7
    }
  ],
  "text": "一览 Yilan•OCR 真机验收\n截图识别文字全部在本机完成，不上传到任何服务器。\nLocal text recognition via Apple Vision, accurate level.\n手机号：13800138000\n邮稍：zhang.san@example.com\n身份证：11010519491231002X\n银行卡：4111 1111 1111 1111\n干扰项：版本 v1.13.2 ｜ 分辨率1024x768 |金额 ￥1,299.00 |日期 2026-12-16 |订单 20261216001"
}
```

### 4.1 `--cli ocr --privacy <png> --json` 原始输出（真机，exit 0）

```json
{
  "app": "yilan",
  "version": "0.1.0",
  "source": "/tmp/m11-ocr-sample.png",
  "width": 2800,
  "height": 1520,
  "block_count": 8,
  "candidate_count": 4,
  "counts": {
    "phone": 1,
    "email": 1,
    "id_card": 1,
    "bank_card": 1
  },
  "candidates": [
    {
      "category": "phone",
      "text": "13800138000",
      "block_index": 3,
      "bbox": {
        "x": 0.040697676028918904,
        "y": 0.689839572027633,
        "w": 0.1598837171282087,
        "h": 0.0294117651487652
      },
      "pixel": {
        "x": 114,
        "y": 427,
        "w": 448,
        "h": 44
      }
    },
    {
      "category": "email",
      "text": "zhang.san@example.com",
      "block_index": 4,
      "bbox": {
        "x": 0.03913115294574622,
        "y": 0.6285148346114063,
        "w": 0.23132082257952008,
        "h": 0.03510119413074697
      },
      "pixel": {
        "x": 110,
        "y": 511,
        "w": 647,
        "h": 54
      }
    },
    {
      "category": "id_card",
      "text": "11010519491231002X",
      "block_index": 5,
      "bbox": {
        "x": 0.04069767759340611,
        "y": 0.5802139035743952,
        "w": 0.21511627197265623,
        "h": 0.029654517926667845
      },
      "pixel": {
        "x": 114,
        "y": 593,
        "w": 602,
        "h": 45
      }
    },
    {
      "category": "bank_card",
      "text": "4111 1111 1111 1111",
      "block_index": 6,
      "bbox": {
        "x": 0.039244184453613745,
        "y": 0.5240641709134128,
        "w": 0.18459302629743304,
        "h": 0.02941176514876509
      },
      "pixel": {
        "x": 110,
        "y": 679,
        "w": 517,
        "h": 44
      }
    }
  ],
  "text": "一览 Yilan•OCR 真机验收\n截图识别文字全部在本机完成，不上传到任何服务器。\nLocal text recognition via Apple Vision, accurate level.\n手机号：13800138000\n邮稍：zhang.san@example.com\n身份证：11010519491231002X\n银行卡：4111 1111 1111 1111\n干扰项：版本 v1.13.2 ｜ 分辨率1024x768 |金额 ￥1,299.00 |日期 2026-12-16 |订单 20261216001"
}
```

## 5 文本准确率（逐行）

| # | 期望 | 识别 | 原样 | NFKC+去空白 |
|---|---|---|---|---|
| 1 | `一览 Yilan · OCR 真机验收` | `一览 Yilan•OCR 真机验收` | 84.2% | 93.3% |
| 2 | `截图识别文字全部在本机完成，不上传到任何服务器。` | `截图识别文字全部在本机完成，不上传到任何服务器。` | 100.0% | 100.0% |
| 3 | `Local text recognition via Apple Vision, accurate level.` | `Local text recognition via Apple Vision, accurate level.` | 100.0% | 100.0% |
| 4 | `手机号：13800138000` | `手机号：13800138000` | 100.0% | 100.0% |
| 5 | `邮箱：zhang.san@example.com` | `邮稍：zhang.san@example.com` | 95.8% | 95.8% |
| 6 | `身份证：11010519491231002X` | `身份证：11010519491231002X` | 100.0% | 100.0% |
| 7 | `银行卡：4111 1111 1111 1111` | `银行卡：4111 1111 1111 1111` | 100.0% | 100.0% |
| 8 | `干扰项：版本 v1.13.2 ｜ 分辨率 1024x768 ｜ 金额 ¥1,299.00 ｜ 日期 2026-12-16 ｜ 订单 20261216001` | `干扰项：版本 v1.13.2 ｜ 分辨率1024x768 |金额 ￥1,299.00 |日期 2026-12-16 |订单 20261216001` | 89.6% | 100.0% |

- 原样字符级准确率：**95.38%**（248/260）
- 归一化（NFKC + 去空白）字符级准确率：**99.14%**（231/233）
- 逐字完全一致：**5/8** 行
- 误差集中在标点：`·`→`•`、`｜`→`|`、`¥`→`￥`、分行处丢空格；`箱`→`稍` 一处汉字误识

## 6 隐私打码候选

```json
[
  {
    "category": "phone",
    "text": "13800138000",
    "block_index": 3,
    "bbox": {
      "x": 0.040697676028918904,
      "y": 0.689839572027633,
      "w": 0.1598837171282087,
      "h": 0.0294117651487652
    },
    "pixel": {
      "x": 114,
      "y": 427,
      "w": 448,
      "h": 44
    }
  },
  {
    "category": "email",
    "text": "zhang.san@example.com",
    "block_index": 4,
    "bbox": {
      "x": 0.03913115294574622,
      "y": 0.6285148346114063,
      "w": 0.23132082257952008,
      "h": 0.03510119413074697
    },
    "pixel": {
      "x": 110,
      "y": 511,
      "w": 647,
      "h": 54
    }
  },
  {
    "category": "id_card",
    "text": "11010519491231002X",
    "block_index": 5,
    "bbox": {
      "x": 0.04069767759340611,
      "y": 0.5802139035743952,
      "w": 0.21511627197265623,
      "h": 0.029654517926667845
    },
    "pixel": {
      "x": 114,
      "y": 593,
      "w": 602,
      "h": 45
    }
  },
  {
    "category": "bank_card",
    "text": "4111 1111 1111 1111",
    "block_index": 6,
    "bbox": {
      "x": 0.039244184453613745,
      "y": 0.5240641709134128,
      "w": 0.18459302629743304,
      "h": 0.02941176514876509
    },
    "pixel": {
      "x": 110,
      "y": 679,
      "w": 517,
      "h": 44
    }
  }
]
```

```json
{
  "phone": 1,
  "email": 1,
  "id_card": 1,
  "bank_card": 1
}
```

| # | 类别 | 像素框 (x,y,w×h) | 命中原文 |
|---|---|---|---|
| 1 | phone | `114,427,448×44` | 13800138000 |
| 2 | email | `110,511,647×54` | zhang.san@example.com |
| 3 | id_card | `114,593,602×45` | 11010519491231002X |
| 4 | bank_card | `110,679,517×44` | 4111 1111 1111 1111 |

- 干扰行 `版本 v1.13.2 ｜ 分辨率 1024x768 ｜ 金额 ¥1,299.00 ｜ 日期 2026-12-16 ｜ 订单 20261216001` → **0 候选**（无手机号 / 邮箱 / 身份证 / 银行卡）
- 候选框取命中所在**整块**文本的框：块内混排的非敏感文字会一起被打码，偏安全（Vision 不给字符级框，不臆造）
- 已修误伤：初版对身份证号 `11010519491231002X` 同时报了手机号 `19491231002`——`scan` 只把命中片段交给边界判定，看不到前一个数字；已改为传「整块文本 + 命中偏移」，并加单测 `phone_not_matched_inside_id_card_number` 锁住

## 7 边界用例（真机实测）

| 输入 | 结果 |
|---|---|
| 64×64 纯色图（`#C9CDD3`） | `Ok`，`blocks: []`，不 panic |
| 96×96 随机噪声图 | `Ok`，`blocks: []`（0 块，识别不出文字），不 panic |
| 1×1 白图 | `Ok`，`blocks: []`（引擎对边长 < 8px 直接按无文字处理；Vision 本身对 1×1 会报错） |
| 0 字节文件 / 任意文本改名 .png | `Err(Decode)`，不 panic |
| 不存在的路径 | `Err(Io)`，不 panic |
| 非 macOS | `Err(Unsupported)`（文案「当前平台不支持本地 OCR（仅 macOS Vision）」） |

## 8 依赖与体积增量

| 项 | 数值 |
|---|---|
| 新增 crate | `objc2-vision 0.3.2`（依赖 `objc2` / `objc2-foundation` / `objc2-core-foundation`，三者本仓已有） |
| `Cargo.lock` 行数变化 | 5697 → 5710（**+13**；仅 `objc2-vision` 包条目 + `yilan-core` 的 `regex` 依赖边） |
| 独立 temp target 冷编译（7 个 crate） | **26.45s**（`objc2` / `objc2-encode` / `bitflags` / `objc2-core-foundation` / `objc2-foundation` / `objc2-vision`） |
| 仓内热依赖后补编译 | **5.64s**（`objc2`、`objc2-foundation` 已编译，只补 `objc2-vision` + 平台层） |
| 单次识别耗时 | 2800×1520 图约 **1.4s**（含 Vision 首次加载模型；不含编译） |

`regex 1` 已在锁文件里（Tauri 传递依赖），加进 `yilan-core` 不新增 crate、不新增下载。

## 9 未验证 / 已知限制

1. **`--cli ocr` 已接线并真机跑通**（exit 0 / 1 / 2 三档见 §2）；`--json` 与 `--csv` 对 ocr 都按 JSON 输出（与其它子命令默认形态一致，未新增 CSV 分支）。
2. **覆盖层 `⌘O` 未接**：本轮只做引擎与纯逻辑（按任务分工，UI 由后续任务接）。
3. **Windows / Linux 无真机**：只有编译期桩与单测断言，未在真机跑过。
4. **大图耗时未压测**：只测了 2800×1520；4K / 多屏拼接图未测。
5. **打码粒度是块级**：字符级框 Vision 不提供；候选框落在整块文本上。
6. **OCR 非确定性标点**：`·`→`•`、`｜`→`|`、`¥`→`￥` 未做后处理纠正（属 Vision 输出）。
7. **隐私白名单范围**：手机号仅中国大陆 `1[3-9]` 11 位（允许单空格 / 连字符分隔）；身份证仅 18 位（15 位旧证不识别）；银行卡 16–19 位且过 Luhn；邮箱要求顶级域 2–24 字母。
8. **1×1 / <8px 图**：Vision 会拒绝，引擎统一按「无文字」返回空列表，不报错（语义选择，非 Vision 原生行为）。

## 10 门禁（最终态，2026-12-16）

| 命令 | 结果 |
|---|---|
| `cargo ck` | **exit 0**（无 warning） |
| `cargo t` | **exit 0**：800 passed / 0 failed / 4 ignored |
| OCR 相关单测 | **30 条全绿**：`yilan-core` 20（坐标换算 / 归行 / 拼文本 / 错误分支 / 隐私四类正反例）、`yilan-platform` 7（缺文件 / 非图片 / RGBA 长度 / 纯色 / 噪声 / 1×1 / RGBA≡PNG）、`yilan-desktop` CLI 3（参数 / 错误 / exit 1） |
| 手动探针（ignored） | `ocr_selftest_probe`：需要 `YILAN_OCR_PNG` 才跑，用于出 §4 原始 JSON |
| `cargo clippy -D warnings` | 本次改动文件 **0 告警**；workspace 仅剩 1 处非本次改动告警：`apps/yilan-desktop/src/token/mod.rs:354`（`clippy::items_after_test_module`，token 归属，已告知对方） |

未 commit（按任务纪律）。
