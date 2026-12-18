//! 滚动截图拼接的单测：合成纹理 → 打乱偏移切段 → 复原 → 与整图 hash 对照。

use sha2::{Digest, Sha256};

use super::*;

/// splitmix64：给纹理行生成确定但看起来随机的值。
fn mix(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = value;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// 已知纹理的整图：每行颜色由 (seed, y) 决定，行之间几乎不会重复。
fn texture(width: u32, height: u32, seed: u64) -> Frame {
    let mut rgba = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height {
        let row_seed = mix(seed ^ (y as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        for x in 0..width {
            let pixel = mix(row_seed ^ x as u64);
            rgba.extend_from_slice(&[
                (pixel & 0xFF) as u8,
                ((pixel >> 8) & 0xFF) as u8,
                ((pixel >> 16) & 0xFF) as u8,
                255,
            ]);
        }
    }
    Frame::new(width, height, rgba).expect("纹理帧字节数合法")
}

/// 从整图切一段（模拟一屏抓图）。
fn slice(full: &Frame, y0: u32, height: u32) -> Frame {
    let stride = full.width as usize * 4;
    let start = y0 as usize * stride;
    let end = start + height as usize * stride;
    Frame::new(full.width, height, full.rgba[start..end].to_vec()).expect("切片帧合法")
}

fn digest(frame: &Frame) -> String {
    let mut hasher = Sha256::new();
    hasher.update(&frame.rgba);
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[test]
fn stitching_replays_irregular_offsets_into_the_same_image() {
    let full = texture(12, 2_400, 7);
    // 段偏移故意不规则：有 430、520、430 三种跨度，全部大于最小重叠。
    let offsets = [0_u32, 430, 950, 1_380, 1_800];
    let viewport = 600_u32;
    let mut stitcher = Stitcher::new(slice(&full, offsets[0], viewport));
    for (index, offset) in offsets.iter().enumerate().skip(1) {
        let frame = slice(&full, *offset, viewport);
        let expected = (offsets[index] - offsets[index - 1]) as usize;
        let outcome = stitcher.push(&frame, expected);
        assert!(
            outcome.is_appended(),
            "第 {index} 段应拼接成功，实际 {outcome:?}"
        );
    }
    assert_eq!(stitcher.segments(), offsets.len());
    assert_eq!(stitcher.height(), 2_400);
    let stitched = stitcher.into_frame();
    // 复原结果必须与整图逐字节一致（行指纹去重不丢行、不重复行）。
    assert_eq!(digest(&stitched), digest(&full));
}

#[test]
fn overlap_rows_are_deduped_exactly_once() {
    let full = texture(6, 500, 11);
    let mut stitcher = Stitcher::new(slice(&full, 0, 200));
    let outcome = stitcher.push(&slice(&full, 150, 200), 150);
    assert_eq!(
        outcome,
        StitchOutcome::Appended {
            delta: 150,
            overlap: 50
        }
    );
    assert_eq!(stitcher.height(), 350);
    assert_eq!(
        digest(&stitcher.into_frame()),
        digest(&slice(&full, 0, 350))
    );
}

#[test]
fn unchanged_frame_reports_no_change() {
    let frame = texture(8, 200, 3);
    let mut stitcher = Stitcher::new(frame.clone());
    let outcome = stitcher.push(&frame, 100);
    assert_eq!(outcome, StitchOutcome::NoChange);
    assert_eq!(outcome.code(), "no_change");
    assert!(!outcome.is_appended());
    assert_eq!(stitcher.height(), 200);
    assert_eq!(stitcher.segments(), 1);
}

#[test]
fn unrelated_frame_reports_jump_and_keeps_output() {
    let mut stitcher = Stitcher::new(texture(8, 200, 3));
    let before = digest(&stitcher.clone().into_frame());
    let outcome = stitcher.push(&texture(8, 200, 4), 100);
    assert_eq!(outcome, StitchOutcome::Jump);
    assert_eq!(outcome.label(), "检测到跳变，已截断");
    assert_eq!(stitcher.height(), 200);
    assert_eq!(digest(&stitcher.into_frame()), before);
}

#[test]
fn overlap_below_minimum_is_too_small() {
    let full = texture(6, 1_400, 5);
    let mut stitcher = Stitcher::new(slice(&full, 0, 600));
    // 滚 580 行只剩 20 行重叠 < MIN_OVERLAP_ROWS。
    let outcome = stitcher.push(&slice(&full, 580, 600), 580);
    assert_eq!(outcome, StitchOutcome::TooSmall);
    assert_eq!(stitcher.height(), 600);
}

#[test]
fn find_overlap_needs_enough_rows() {
    let prev = vec![1_u64, 2, 3, 4, 5];
    assert_eq!(find_overlap(&prev, &[4_u64, 5], 4), None);
    let long_prev: Vec<u64> = (0..100).collect();
    let next: Vec<u64> = (40..100).collect();
    assert_eq!(
        find_overlap(&long_prev, &next, 40),
        Some(Overlap {
            delta: 40,
            overlap: 60
        })
    );
}

#[test]
fn expected_delta_breaks_uniform_ties() {
    // 整段同色时任何偏移都能匹配：按期望偏移择近，结果稳定可复现。
    let prev = vec![7_u64; 200];
    let next = vec![7_u64; 120];
    assert_eq!(
        find_overlap(&prev, &next, 60),
        Some(Overlap {
            delta: 60,
            overlap: 120
        })
    );
    assert_eq!(
        find_overlap(&prev, &next, 81),
        Some(Overlap {
            delta: 81,
            overlap: 119
        })
    );
}

#[test]
fn row_hash_notices_a_single_pixel_change() {
    let mut row = vec![10_u8, 20, 30, 255, 40, 50, 60, 255];
    let first = row_hash(&row);
    row[1] = 21;
    assert_ne!(first, row_hash(&row));
    // 行长度也参与指纹：不会把「短行 + 0」当成同一行。
    assert_ne!(row_hash(&[1, 2, 3, 4]), row_hash(&[1, 2, 3, 4, 0, 0, 0, 0]));
}

#[test]
fn frame_rejects_size_mismatch() {
    assert!(Frame::new(0, 10, Vec::new()).is_none());
    assert!(Frame::new(2, 2, vec![0; 4]).is_none());
    assert!(Frame::new(2, 2, vec![0; 16]).is_some());
}

#[test]
fn stitcher_stops_at_segment_guard() {
    let full = texture(4, 4_200, 21);
    let mut stitcher = Stitcher::new(slice(&full, 0, 200));
    for index in 1..MAX_SEGMENTS {
        // 每段滚 100 行：重叠 100 行，远大于最小重叠。
        let offset = (index * 100) as u32;
        let outcome = stitcher.push(&slice(&full, offset, 200), 100);
        assert!(outcome.is_appended(), "第 {index} 段应成功：{outcome:?}");
    }
    assert_eq!(stitcher.segments(), MAX_SEGMENTS);
    let extra = stitcher.push(&slice(&full, (MAX_SEGMENTS * 100) as u32, 200), 100);
    assert_eq!(extra, StitchOutcome::Full);
}
#[test]
fn jitter_of_two_rows_still_matches() {
    let full = texture(8, 1_200, 3);
    let mut stitcher = Stitcher::new(slice(&full, 0, 600));
    // 期望滚 300，实际滚了 302（1–2px 取整误差）：仍要认出来并接上。
    let outcome = stitcher.push(&slice(&full, 302, 600), 300);
    assert_eq!(
        outcome,
        StitchOutcome::Appended {
            delta: 302,
            overlap: 298
        }
    );
    assert_eq!(stitcher.height(), 902);
    assert_eq!(
        digest(&stitcher.into_frame()),
        digest(&slice(&full, 0, 902))
    );
}

#[test]
fn noisy_bottom_rows_do_not_break_overlap() {
    // 真机实测：选区底边被 Dock 盖住 5pt（10 行）时，整帧偏移仍要能对上。
    let full = texture(12, 1_600, 31);
    let mut prev = slice(&full, 0, 700);
    let mut next = slice(&full, 560, 700);
    for frame in [&mut prev, &mut next] {
        let stride = frame.width as usize * 4;
        let start = (frame.height as usize - 10) * stride;
        let noise: Vec<u8> = (0..frame.rgba.len() - start)
            .map(|index| ((index * 37 + 11) % 251) as u8)
            .collect();
        frame.rgba[start..].copy_from_slice(&noise);
    }
    let overlap = find_overlap(&prev.row_hashes(), &next.row_hashes(), 560);
    assert_eq!(
        overlap,
        Some(Overlap {
            delta: 560,
            overlap: 140
        })
    );
    // 旧口径（逐行全等）会把这种情况误判成跳变：直接验证噪声确实存在。
    assert!(prev.row_hashes()[699] != full.row_hashes()[699]);
}

#[test]
fn flat_uniform_page_prefers_expected_delta() {
    // 整页同色时任何偏移都能对上：必须靠期望偏移锁定，不能乱跳。
    let mut stitcher = Stitcher::new(Frame::new(4, 400, vec![9; 4 * 400 * 4]).unwrap());
    let next = Frame::new(4, 400, vec![9; 4 * 400 * 4]).unwrap();
    // 与上一帧内容完全一致 → 先被 NoChange 拦下。
    assert_eq!(stitcher.push(&next, 320), StitchOutcome::NoChange);
}

#[test]
fn scroll_mode_parses_and_plans_by_mode() {
    for mode in ScrollMode::ALL {
        assert_eq!(ScrollMode::parse(mode.as_str()), Some(mode));
    }
    assert_eq!(ScrollMode::parse("bogus"), None);
    assert_eq!(ScrollMode::parse(" manual "), Some(ScrollMode::Manual));

    let auto = plan(ScrollMode::Auto, 32_768);
    assert!(auto.auto_scroll && auto.flip_on_first_no_change);
    assert_eq!(auto.direction, 1);
    let manual = plan(ScrollMode::Manual, 32_768);
    assert!(!manual.auto_scroll && !manual.flip_on_first_no_change);
    assert_eq!(manual.direction, 1);
    let up = plan(ScrollMode::Up, 32_768);
    assert!(up.auto_scroll && !up.flip_on_first_no_change);
    assert_eq!(up.direction, -1);
}

#[test]
fn max_height_clamps_to_32768_through_400000() {
    assert_eq!(clamp_max_height(-1), 32_768);
    assert_eq!(clamp_max_height(0), 32_768);
    assert_eq!(clamp_max_height(32_767), 32_768);
    assert_eq!(clamp_max_height(32_768), 32_768);
    assert_eq!(clamp_max_height(100_000), 100_000);
    assert_eq!(clamp_max_height(400_000), 400_000);
    assert_eq!(clamp_max_height(400_001), 400_000);
    assert_eq!(plan(ScrollMode::Auto, 999_999).max_height, 400_000);
    assert_eq!(plan(ScrollMode::Auto, 1).max_height, 32_768);

    let first = texture(4, 100, 9);
    assert_eq!(Stitcher::with_limit(first.clone(), 10).max_height(), 32_768);
    assert_eq!(Stitcher::with_limit(first, 999_999).max_height(), 400_000);
}

#[test]
fn stop_reason_maps_to_three_states() {
    assert_eq!(classify_stop("complete", 1), ScrollStop::Success);
    assert_eq!(classify_stop("no_change", 2), ScrollStop::Success);
    assert_eq!(classify_stop("cancelled", 1), ScrollStop::Partial);
    assert_eq!(classify_stop("jump", 3), ScrollStop::Partial);
    assert_eq!(classify_stop("too_small", 2), ScrollStop::Partial);
    assert_eq!(classify_stop("full", 2), ScrollStop::Partial);
    assert_eq!(classify_stop("no_scroll", 1), ScrollStop::Failed);
    assert_eq!(classify_stop("no_scroll", 2), ScrollStop::Partial);
    assert_eq!(classify_stop("no_change", 1), ScrollStop::Failed);
    assert_eq!(classify_stop("jump", 0), ScrollStop::Failed);
    assert_eq!(classify_stop("anything", 2), ScrollStop::Failed);
    assert_eq!(ScrollStop::Success.as_str(), "success");
    assert_eq!(ScrollStop::Partial.as_str(), "partial");
    assert_eq!(ScrollStop::Failed.as_str(), "failed");
}

#[test]
fn raised_max_height_stitches_past_the_old_32768_edge() {
    let viewport = 2_000_u32;
    let step = 1_900_u32;
    let full = texture(8, 40_000, 41);
    // 默认上限：滚到 32768 附近就 Full，保留已拼前段。
    let mut default_limit = Stitcher::new(slice(&full, 0, viewport));
    for index in 1..=17 {
        let frame = slice(&full, index * step, viewport);
        let outcome = default_limit.push(&frame, step as usize);
        if index <= 16 {
            assert!(
                outcome.is_appended(),
                "默认上限第 {index} 段应成功：{outcome:?}"
            );
        } else {
            assert_eq!(outcome, StitchOutcome::Full);
        }
    }
    assert_eq!(default_limit.height(), 32_400);

    // 放宽到 100000：同一批帧能一直拼到 40000。
    let mut raised = Stitcher::with_limit(slice(&full, 0, viewport), 100_000);
    for index in 1..=20 {
        let outcome = raised.push(&slice(&full, index * step, viewport), step as usize);
        assert!(
            outcome.is_appended(),
            "放宽上限第 {index} 段应成功：{outcome:?}"
        );
    }
    assert_eq!(raised.height(), 40_000);
    assert_eq!(digest(&raised.into_frame()), digest(&full));
}

#[test]
fn byte_budget_and_width_are_memory_guards() {
    let full = texture(8, 1_000, 13);
    let first = slice(&full, 0, 200);
    // 预算刚好容下首帧：任何追加都超预算 → Full（不 panic、不增长）。
    let mut budget = Stitcher::with_budget(first.clone(), 32_768, 8 * 200 * 4);
    assert_eq!(
        budget.push(&slice(&full, 100, 200), 100),
        StitchOutcome::Full
    );
    assert_eq!(budget.height(), 200);

    // 宽度超过 MAX_WIDTH：直接拒绝（Jump 之前先判宽度护栏）。
    let wide = Frame::new(MAX_WIDTH + 1, 2, vec![0; (MAX_WIDTH as usize + 1) * 2 * 4]).unwrap();
    let mut stitcher = Stitcher::new(wide.clone());
    assert_eq!(stitcher.push(&wide, 1), StitchOutcome::Full);
}
