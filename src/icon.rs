//! 프로그램 아이콘을 코드로 생성 (외부 에셋 불필요).
//! 어두운 둥근 사각 배경 + 빗자루 모양 마크.

const S: i32 = 64;

pub struct IconRgba {
    pub rgba: Vec<u8>,
    pub size: i32,
}

pub fn generate() -> IconRgba {
    let mut px = vec![0u8; (S * S * 4) as usize];

    let mut set = |x: i32, y: i32, c: [u8; 4]| {
        if (0..S).contains(&x) && (0..S).contains(&y) {
            let i = ((y * S + x) * 4) as usize;
            // 알파 블렌딩
            let a = c[3] as f32 / 255.0;
            if a >= 1.0 {
                px[i..i + 4].copy_from_slice(&c);
            } else {
                for k in 0..3 {
                    px[i + k] = (px[i + k] as f32 * (1.0 - a) + c[k] as f32 * a).round() as u8;
                }
                px[i + 3] = px[i + 3].max(c[3]);
            }
        }
    };

    let bg_top = [34u8, 44, 60, 255];
    let bg_bot = [15u8, 21, 31, 255];

    // 둥근 사각 배경 + 세로 그라데이션
    let radius = 14.0f32;
    for y in 0..S {
        let t = y as f32 / (S - 1) as f32;
        let row = [
            lerp(bg_top[0], bg_bot[0], t),
            lerp(bg_top[1], bg_bot[1], t),
            lerp(bg_top[2], bg_bot[2], t),
            255,
        ];
        for x in 0..S {
            if in_rounded(x, y, S, radius) {
                set(x, y, row);
            }
        }
    }

    let handle = [216u8, 222, 233, 255];
    let brush = [76u8, 194, 168, 255];
    let bristle = [156u8, 220, 202, 255];
    let spark = [255u8, 216, 102, 255];

    // 손잡이 (수직, 살짝 기울임)
    for y in 12..=33 {
        let cx = 32 + ((34 - y) / 8); // 미세한 기울기
        for dx in -2..=2 {
            set(cx + dx, y, handle);
        }
    }
    // 손잡이 끝 마디
    for dx in -4..=4 {
        set(32 + dx, 12, handle);
        set(32 + dx, 11, handle);
    }

    // 빗자루 헤드 (사다꼴)
    for y in 34..=40 {
        let half = 5 + (y - 34);
        for dx in -half..=half {
            set(32 + dx, y, brush);
        }
    }
    // 빗살
    for i in -4..=4 {
        let x = 32 + i * 2;
        for y in 41..=49 {
            set(x, y, bristle);
        }
    }
    for dx in -9..=9 {
        set(32 + dx, 49, bristle);
    }

    // 반짝이 점 3개
    for (sx, sy, r) in [(12, 14, 3), (50, 20, 2), (46, 44, 2)] {
        fill_circle(&mut set, sx, sy, r, spark);
    }

    IconRgba { rgba: px, size: S }
}

fn fill_circle<F: FnMut(i32, i32, [u8; 4])>(set: &mut F, cx: i32, cy: i32, r: i32, c: [u8; 4]) {
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy <= r * r + r / 2 {
                set(cx + dx, cy + dy, c);
            }
        }
    }
}

fn lerp(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round() as u8
}

fn in_rounded(x: i32, y: i32, size: i32, radius: f32) -> bool {
    let r = radius;
    let (cx, cy) = (
        radius.clamp(0.0, size as f32 / 2.0),
        radius.clamp(0.0, size as f32 / 2.0),
    );
    let qx = x as f32;
    let qy = y as f32;
    let (ax, ay) = (
        qx.clamp(cx, size as f32 - cx),
        qy.clamp(cy, size as f32 - cy),
    );
    let (dx, dy) = (qx - ax, qy - ay);
    // 코너 영역에서만 원 판정, 내부는 항상 true
    let in_corner_zone = qx < cx || qx > size as f32 - cx || qy < cy || qy > size as f32 - cy;
    if !in_corner_zone {
        return true;
    }
    dx * dx + dy * dy <= r * r
}
