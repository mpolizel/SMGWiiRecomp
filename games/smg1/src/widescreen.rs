//! Ultrawide: the game's own 16:9 support, widened to any aspect ratio, as Galaxy 2's port does
//! it (`game/app/src/widescreen.rs`, whose notes say more), with Galaxy 1's addresses and widths.
//!
//! With the console set to 16:9 the game works in a "layout width" of 832 units by 456 (608 in
//! 4:3), and its camera has a 16:9 aspect ratio written into the code; culling asks the camera.
//! The port asks for a layout width and a camera aspect ratio that match the picture instead, so
//! the 3D view and what follows that width (the safe area, positions to and from the screen)
//! widen with it, and the renderer draws the 640-pixel framebuffer correspondingly wider.
//!
//! Menus and the HUD are layouts made for a 608×456 (4:3) screen and drawn across the whole
//! picture. Their "location adjust" panes anchor parts of the screen: an anchor's position spreads
//! with the picture, while what hangs from it is narrowed by 0.75 to keep its shape (Galaxy 1's
//! constant; Galaxy 2 has 608/812). The port narrows that much more as the picture is wider than
//! 16:9, and then either leaves the anchors where they spread to (HUD at the screen edges) or
//! pulls them in to where they sit on a 16:9 screen (HUD in a centred 16:9 area). Backdrops made
//! to cover a 16:9 screen are stretched to cover the wider one; banners with no anchor are
//! narrowed about their group, so they keep their shape; in the centred HUD, panes the game parks
//! just past the 16:9 edge are not drawn.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use sb4_host::Cpu;
use sb4_runtime::{Mem, ps::Ps};

/// The game's layout width on a 16:9 console.
const NATIVE_WIDTH: u32 = 832;

/// The aspect ratio the game's 16:9 mode stands for.
const NATIVE_ASPECT: f64 = 16.0 / 9.0;

/// The width of the space layouts are made in, and drawn across the whole picture.
const LAYOUT_SPACE_WIDTH: f32 = 608.0;

/// How the console narrows what hangs from an anchor at 16:9 (0.75), and the 16:9 width that
/// stands for in layout units (608 / 0.75).
const NATIVE_NARROWING: f32 = 0.75;
const HUD_NATIVE_WIDTH: f32 = LAYOUT_SPACE_WIDTH / NATIVE_NARROWING;

/// That narrowing, in the game's constant data. Its only reader is the layout setup at
/// 0x803670fc, which hands it to each layout's draw info.
const HUD_SCALE: u32 = 0x806a_c6d4;

/// nw4r layout draw info: the anchors' narrowing across (from [`HUD_SCALE`]), the flag byte,
/// and its "location adjust" bit (as in Galaxy 2).
const DRAW_INFO_ADJUST_X: u32 = 0x44;
const DRAW_INFO_FLAGS: u32 = 0x50;
const DRAW_INFO_LOCATION_ADJUST: u8 = 0x20;

/// nw4r layout pane (`Pane::CalculateMtx` at 0x8000c244, `Pane::Draw` at 0x8000c53c). This older
/// nw4r has the fields from its alpha on 4 bytes earlier than Galaxy 2's.
const PANE_LINK: u32 = 0x04;
const PANE_PARENT: u32 = 0x0c;
const PANE_CHILDREN: u32 = 0x14;
const PANE_TRANSLATE_X: u32 = 0x2c;
const PANE_SCALE_X: u32 = 0x44;
const PANE_WIDTH: u32 = 0x4c;
/// The pane's matrix into the layout's view, 3×4 row-major; row 0 gives x.
const PANE_GLOBAL_MATRIX: u32 = 0x84;
const PANE_BASE_POSITION: u32 = 0xb6;
const PANE_FLAGS: u32 = 0xb7;
const PANE_NAME: u32 = 0xb8;
const PANE_VISIBLE: u8 = 0x01;
const PANE_LOCATION_ADJUST: u8 = 0x04;
/// The classes of a plain pane (which draws nothing itself), a picture and a text.
const NULL_PANE_VTABLE: u32 = 0x8055_0078;
const PICTURE_VTABLE: u32 = 0x8055_0130;
const TEXT_VTABLE: u32 = 0x8055_0198;

/// How wide, as a share of a 16:9 screen, a pane must be on a 16:9 console to count as made to
/// cover it.
const COVERS_16_9: std::ops::RangeInclusive<f32> = 0.97..=1.1;

/// A pane not under any anchor this wide (in 608 units) covers the picture whatever its width.
const COVERS_PICTURE: f32 = 0.97 * LAYOUT_SPACE_WIDTH;

/// Backdrops are stretched this little bit past the picture's edges, so rounding never leaves a
/// hairline.
const OVERSCAN: f32 = 1.002;

/// The framebuffer's width, which the whole picture's width is drawn in.
const FRAME_WIDTH: f32 = 640.0;

/// The layout width in use.
static LAYOUT_WIDTH: AtomicU32 = AtomicU32::new(NATIVE_WIDTH);

/// The picture's aspect ratio (`f64` bits), which the camera is given.
static ASPECT: AtomicU64 = AtomicU64::new(0x3ffc_71c7_1c71_c71c); // 16:9

/// The HUD's anchors stay where they spread to, at the edges of a wider picture.
static HUD_AT_EDGES: AtomicBool = AtomicBool::new(false);

/// Development aid (`SB4_TRACE_PANES`): print every layout pane's placement.
fn tracing() -> bool {
    static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TRACE.get_or_init(|| std::env::var_os("SB4_TRACE_PANES").is_some())
}

unsafe extern "Rust" {
    /// GX `GXBegin(primitive, format, vertices)`.
    safe fn fn_804ba6b0(c: &mut Cpu);
    /// Writes a vertex's position (f1, f2, f3) to the graphics pipe.
    safe fn fn_80402dcc(c: &mut Cpu);
    /// nw4r `Pane::CalculateMtx(this, drawInfo)`: the pane's matrices, then its children's.
    safe fn orig_fn_8000c244(c: &mut Cpu);
    /// nw4r `Pane::Draw(this, drawInfo)`.
    safe fn orig_fn_8000c53c(c: &mut Cpu);
    /// The width kept clear of the screen's edges, in layout units.
    safe fn orig_fn_803f6b74(c: &mut Cpu);
    /// Framebuffer position to layout units, and back.
    safe fn orig_fn_803f6cd0(c: &mut Cpu);
    safe fn orig_fn_803f6d84(c: &mut Cpu);
}

/// The layout width for a picture of the given aspect ratio: the 16:9 width scaled by how much
/// wider the picture is, and from 608 at 4:3 to 832 at 16:9 in between, rounded to an even
/// number.
pub fn layout_width(aspect: f64) -> u32 {
    let aspect = if aspect.is_finite() && aspect > 0.0 { aspect } else { NATIVE_ASPECT };
    let (wide, narrow) = (f64::from(NATIVE_WIDTH), f64::from(LAYOUT_SPACE_WIDTH));
    let width = if aspect >= NATIVE_ASPECT {
        wide * aspect / NATIVE_ASPECT
    } else {
        const STANDARD: f64 = 4.0 / 3.0;
        narrow + (wide - narrow) * ((aspect - STANDARD) / (NATIVE_ASPECT - STANDARD)).max(0.0)
    };
    2 * (width / 2.0).round() as u32
}

/// How the HUD's anchored panes are narrowed in a picture `width` layout units wide: the
/// console's 0.75 at 16:9, that much more for a wider picture.
fn hud_narrowing(width: u32) -> f32 {
    LAYOUT_SPACE_WIDTH / (HUD_NATIVE_WIDTH * width as f32 / NATIVE_WIDTH as f32)
}

/// Sets the picture's aspect ratio, and whether the HUD goes to the edges of a wider picture.
/// Called before the game starts, and again when the aspect ratio changes while it runs.
pub fn configure(mem: &Mem, aspect: f64, hud_at_edges: bool) {
    let aspect = aspect.max(4.0 / 3.0);
    let width = layout_width(aspect);
    LAYOUT_WIDTH.store(width, Ordering::Relaxed);
    ASPECT.store(aspect.to_bits(), Ordering::Relaxed);
    HUD_AT_EDGES.store(hud_at_edges, Ordering::Relaxed);
    // (Narrower than 16:9, less and less, down to none at 4:3.)
    mem.wf32(HUD_SCALE, hud_narrowing(width).min(1.0));
}

/// A new aspect ratio while the game runs.
pub fn reshape(mem: &Mem, aspect: f64) {
    configure(mem, aspect, HUD_AT_EDGES.load(Ordering::Relaxed));
}

/// Moves the HUD to the edges of a wider picture, or back into its centred 16:9 area.
pub fn set_hud_at_edges(on: bool) {
    HUD_AT_EDGES.store(on, Ordering::Relaxed);
}

/// How much wider than 16:9 the picture is.
fn widening() -> f32 {
    LAYOUT_WIDTH.load(Ordering::Relaxed) as f32 / NATIVE_WIDTH as f32
}

/// The game's layout width (`r3`): 608 or 832 by the console's aspect setting; here the width
/// for the picture's aspect ratio.
#[unsafe(no_mangle)]
pub fn hle_layout_width(c: &mut Cpu) {
    c.r[3] = LAYOUT_WIDTH.load(Ordering::Relaxed);
}

/// The camera's aspect ratio (`f1`): 16:9 on a 16:9 console (the layout width over the
/// framebuffer height in 4:3); here the picture's. Culling asks the camera too.
#[unsafe(no_mangle)]
pub fn hle_camera_aspect(c: &mut Cpu) {
    c.f[1] = Ps::s(f64::from_bits(ASPECT.load(Ordering::Relaxed)));
}

/// The width kept clear of the screen's edges (`r3`), in layout units: the same share of the
/// wider picture.
#[unsafe(no_mangle)]
pub fn hle_safe_width(c: &mut Cpu) {
    orig_fn_803f6b74(c);
    c.r[3] = (c.r[3] as i32 as f32 * widening()).round() as i32 as u32;
}

/// The left edge of that width (`r3`): centred in the layout width.
#[unsafe(no_mangle)]
pub fn hle_safe_left(c: &mut Cpu) {
    hle_safe_width(c);
    c.r[3] = ((LAYOUT_WIDTH.load(Ordering::Relaxed) as i32 - c.r[3] as i32) / 2) as u32;
}

/// The right edge of that width (`r3`).
#[unsafe(no_mangle)]
pub fn hle_safe_right(c: &mut Cpu) {
    hle_safe_width(c);
    c.r[3] = ((LAYOUT_WIDTH.load(Ordering::Relaxed) as i32 + c.r[3] as i32) / 2) as u32;
}

/// A position in the framebuffer (`r4`: x, y) in layout units (into `r3`). The game works it out
/// with the 16:9 width written into the code.
#[unsafe(no_mangle)]
pub fn hle_to_screen(c: &mut Cpu) {
    let (out, mem) = (c.r[3], c.mem);
    orig_fn_803f6cd0(c);
    mem.wf32(out, mem.rf32(out) * widening());
}

/// A position in layout units (`r4`: x, y) in the framebuffer (into `r3`).
#[unsafe(no_mangle)]
pub fn hle_to_framebuffer(c: &mut Cpu) {
    let (out, mem) = (c.r[3], c.mem);
    orig_fn_803f6d84(c);
    mem.wf32(out, mem.rf32(out) / widening());
}

/// The circle that fades out Mario's shadow towards the edge of the square it is drawn in (`r3`:
/// the centre, `f1`: the radius, `r4` and `r5`: the colours in the middle and at the rim, `r6`:
/// its corners). The game gives it in layout units, so on a wide screen it is too narrow for the
/// square; here it is as wide as it is high in the framebuffer.
#[unsafe(no_mangle)]
pub fn hle_shadow_edge(c: &mut Cpu) {
    const TRIANGLE_FAN: u32 = 0xa0;
    const PIPE: u32 = 0xcc00_8000;
    let mem = c.mem;
    let centre = [0, 4, 8].map(|o| mem.rf32(c.r[3] + o));
    let (radius, middle, rim, corners) = (c.f[1].0 as f32, c.r[4], c.r[5], c.r[6].max(3));
    let across = radius * LAYOUT_WIDTH.load(Ordering::Relaxed) as f32 / FRAME_WIDTH;
    let vertex = |c: &mut Cpu, x: f32, y: f32, color: u32| {
        (c.f[1], c.f[2], c.f[3]) = (Ps::s(f64::from(x)), Ps::s(f64::from(y)), Ps::s(f64::from(centre[2])));
        fn_80402dcc(c);
        mem.w32(PIPE, color);
    };
    (c.r[3], c.r[4], c.r[5]) = (TRIANGLE_FAN, 0, corners + 2);
    fn_804ba6b0(c);
    vertex(c, centre[0], centre[1], middle);
    for i in 0..=corners {
        let (sin, cos) = (std::f32::consts::TAU * i as f32 / corners as f32).sin_cos();
        vertex(c, centre[0] - across * cos, centre[1] + radius * sin, rim);
    }
}

/// Whether a pane `width` units wide in the layout's view, under an anchor, was made to cover a
/// 16:9 screen; `widen` is the layout width over the 16:9 one.
fn covers_16_9(width: f32, widen: f32) -> bool {
    COVERS_16_9.contains(&(width * widen / LAYOUT_SPACE_WIDTH))
}

/// How much to stretch a backdrop `width` units wide in the layout's view so it covers the
/// picture edge to edge.
fn backdrop_stretch(width: f32, widen: f32) -> f32 {
    let share = width * widen / LAYOUT_SPACE_WIDTH;
    widen * (1.0 / share).max(1.0) * OVERSCAN
}

/// Whether any of `pane`'s ancestors is an anchor.
fn anchored_above(mem: Mem, pane: u32) -> bool {
    let mut p = mem.r32(pane + PANE_PARENT);
    for _ in 0..64 {
        if p == 0 {
            return false;
        }
        if mem.r8(p + PANE_FLAGS) & PANE_LOCATION_ADJUST != 0 {
            return true;
        }
        p = mem.r32(p + PANE_PARENT);
    }
    false
}

/// Whether an anchored pane is a picture of a 16:9 screen's width at its own size.
fn backdrop_sized(mem: Mem, pane: u32) -> bool {
    mem.r32(pane) == PICTURE_VTABLE && COVERS_16_9.contains(&(mem.rf32(pane + PANE_WIDTH) / HUD_NATIVE_WIDTH))
}

/// The panes under `pane` and itself, depth first; `None` if the tree looks damaged.
fn each_pane(mem: Mem, pane: u32, mut f: impl FnMut(u32) -> bool) -> Option<()> {
    let mut stack = vec![pane];
    let mut visited = 0;
    while let Some(p) = stack.pop() {
        visited += 1;
        if visited > 4096 || p == 0 {
            return None;
        }
        if !f(p) {
            return Some(());
        }
        let list = p + PANE_CHILDREN;
        let mut node = mem.r32(list);
        for _ in 0..1024 {
            if node == list || node == 0 {
                break;
            }
            stack.push(node - PANE_LINK);
            node = mem.r32(node);
        }
    }
    Some(())
}

/// Whether `pane` or anything under it is an anchor (a damaged tree counts as one).
fn holds_anchor(mem: Mem, pane: u32) -> bool {
    let mut found = false;
    let whole = each_pane(mem, pane, |p| {
        found |= mem.r8(p + PANE_FLAGS) & PANE_LOCATION_ADJUST != 0;
        !found
    });
    found || whole.is_none()
}

/// Whether everything drawn in the pane tree `group` is text, and there is some.
fn all_text(mem: Mem, group: u32) -> bool {
    let (mut text, mut other) = (false, false);
    let whole = each_pane(mem, group, |p| {
        match mem.r32(p) {
            TEXT_VTABLE => text = true,
            NULL_PANE_VTABLE => {}
            _ => other = true,
        }
        !other
    });
    text && !other && whole.is_some()
}

/// For a pane under no anchor: the top-level group it belongs to, if that group holds no anchor.
fn free_group(mem: Mem, pane: u32) -> Option<u32> {
    let mut group = pane;
    for _ in 0..64 {
        let parent = mem.r32(group + PANE_PARENT);
        if parent == 0 {
            return None;
        }
        if mem.r32(parent + PANE_PARENT) == 0 {
            return (!holds_anchor(mem, group)).then_some(group);
        }
        group = parent;
    }
    None
}

/// Scales what a global matrix maps to across by `factor`, about `origin` (in the layout's view).
fn narrow(mem: Mem, matrix: u32, origin: f32, factor: f32) {
    for i in 0..3 {
        mem.wf32(matrix + 4 * i, mem.rf32(matrix + 4 * i) * factor);
    }
    let x = mem.rf32(matrix + 12);
    mem.wf32(matrix + 12, origin + (x - origin) * factor);
}

/// A layout pane's matrices, widened (see the module notes). The game calls this for every pane
/// of every layout it draws, each frame, parents before children.
#[unsafe(no_mangle)]
pub fn hle_pane_matrix(c: &mut Cpu) {
    let width = LAYOUT_WIDTH.load(Ordering::Relaxed);
    let (pane, info, mem) = (c.r[3], c.r[4], c.mem);
    if width == NATIVE_WIDTH || mem.r8(info + DRAW_INFO_FLAGS) & DRAW_INFO_LOCATION_ADJUST == 0 {
        orig_fn_8000c244(c);
        if tracing() {
            trace_pane(mem, pane, info, false);
        }
        return;
    }
    let widen = width as f32 / NATIVE_WIDTH as f32;
    // What text and banners are narrowed by, so they keep the shape they were made in.
    let keep_shape = hud_narrowing(width);
    let anchor = mem.r8(pane + PANE_FLAGS) & PANE_LOCATION_ADJUST != 0;
    let under_anchor = anchored_above(mem, pane);
    let pulled_in = (anchor && !under_anchor && widen > 1.0 && !HUD_AT_EDGES.load(Ordering::Relaxed)).then(|| {
        let x = mem.rf32(pane + PANE_TRANSLATE_X);
        mem.wf32(pane + PANE_TRANSLATE_X, x / widen);
        x
    });
    let banner = (!anchor && !under_anchor).then(|| free_group(mem, pane)).flatten().filter(|&group| all_text(mem, group));
    let narrowed = (banner == Some(pane)).then(|| {
        let scale = mem.rf32(pane + PANE_SCALE_X);
        mem.wf32(pane + PANE_SCALE_X, scale * keep_shape);
        scale
    });
    // An anchor inside an anchor: the console's own narrowing, its outer anchor having made up
    // for the wider picture.
    let nested = (anchor && under_anchor).then(|| {
        let adjust = mem.rf32(info + DRAW_INFO_ADJUST_X);
        mem.wf32(info + DRAW_INFO_ADJUST_X, if widen >= 1.0 { NATIVE_NARROWING } else { hud_narrowing(width).min(1.0) });
        adjust
    });
    orig_fn_8000c244(c);
    if let Some(scale) = narrowed {
        mem.wf32(pane + PANE_SCALE_X, scale);
    }
    if let Some(x) = pulled_in {
        mem.wf32(pane + PANE_TRANSLATE_X, x);
    }
    if let Some(adjust) = nested {
        mem.wf32(info + DRAW_INFO_ADJUST_X, adjust);
    }
    let m = pane + PANE_GLOBAL_MATRIX;
    if anchor || under_anchor {
        let drawn = mem.rf32(pane + PANE_WIDTH) * mem.rf32(m).hypot(mem.rf32(m + 16));
        if widen > 1.0 && backdrop_sized(mem, pane) && covers_16_9(drawn, widen) {
            narrow(mem, m, 0.0, backdrop_stretch(drawn, widen));
        }
    } else if banner.is_some() {
        // Narrowed with its group.
    } else if mem.r32(pane) == TEXT_VTABLE {
        let about = free_group(mem, pane).unwrap_or_else(|| mem.r32(pane + PANE_PARENT));
        if about != 0 {
            narrow(mem, m, mem.rf32(about + PANE_GLOBAL_MATRIX + 12), keep_shape);
        }
    } else if widen > 1.0 && mem.r32(pane) != NULL_PANE_VTABLE && mem.rf32(pane + PANE_WIDTH) < COVERS_PICTURE {
        if let Some(group) = free_group(mem, pane) {
            let origin = mem.rf32(group + PANE_GLOBAL_MATRIX + 12);
            narrow(mem, m, origin, 1.0 / widen);
        }
    }
    if tracing() {
        trace_pane(mem, pane, info, anchor || under_anchor);
    }
}

/// The left and right edges in the layout's view of a pane `size` units big, placed by `base`
/// (nw4r's base position: across + 3 × down) and drawn with matrix row 0 `[m00, m01, _, m03]`.
fn drawn_across(size: (f32, f32), base: u8, row0: [f32; 4]) -> (f32, f32) {
    let (w, h) = size;
    let left = match base % 3 {
        0 => 0.0,
        1 => -w / 2.0,
        _ => -w,
    };
    let top = match base / 3 {
        0 => 0.0,
        1 => h / 2.0,
        _ => h,
    };
    let xs = [(left, top), (left + w, top), (left, top - h), (left + w, top - h)].map(|(x, y)| row0[0] * x + row0[1] * y + row0[3]);
    (xs.iter().copied().fold(f32::INFINITY, f32::min), xs.iter().copied().fold(f32::NEG_INFINITY, f32::max))
}

/// Whether edges `(left, right)` in the layout's view lie wholly outside the centred 16:9 area of
/// a picture `width` layout units wide (the view is ±304 across the whole picture).
fn outside_16_9((left, right): (f32, f32), width: u32) -> bool {
    let half = LAYOUT_SPACE_WIDTH / 2.0 * NATIVE_WIDTH as f32 / width as f32;
    right <= -half || left >= half
}

/// Whether a pane hangs from (or is) an anchor that its layout docks to the screen.
fn docked(mem: Mem, pane: u32) -> bool {
    let mut top_anchor = None;
    let mut p = pane;
    for _ in 0..64 {
        if p == 0 {
            break;
        }
        if mem.r8(p + PANE_FLAGS) & PANE_LOCATION_ADJUST != 0 {
            top_anchor = Some(p);
        }
        p = mem.r32(p + PANE_PARENT);
    }
    let Some(anchor) = top_anchor else { return false };
    let parent = mem.r32(anchor + PANE_PARENT);
    if parent == 0 {
        return true;
    }
    let m = parent + PANE_GLOBAL_MATRIX;
    (mem.rf32(m) - 1.0).abs() < 1e-3 && mem.rf32(m + 12).abs() < 0.5
}

/// A layout pane drawn, with its children. In the centred HUD, a docked pane wholly outside the
/// 16:9 area is not drawn itself: for the call it takes the class of a plain pane.
#[unsafe(no_mangle)]
pub fn hle_pane_draw(c: &mut Cpu) {
    let width = LAYOUT_WIDTH.load(Ordering::Relaxed);
    let (pane, info, mem) = (c.r[3], c.r[4], c.mem);
    let class = mem.r32(pane);
    let hidden = width > NATIVE_WIDTH
        && !HUD_AT_EDGES.load(Ordering::Relaxed)
        && class != NULL_PANE_VTABLE
        && mem.r8(info + DRAW_INFO_FLAGS) & DRAW_INFO_LOCATION_ADJUST != 0
        && mem.r8(pane + PANE_FLAGS) & PANE_VISIBLE != 0
        && !backdrop_sized(mem, pane)
        && docked(mem, pane)
        && outside_16_9(pane_across(mem, pane), width);
    if !hidden {
        orig_fn_8000c53c(c);
        return;
    }
    if tracing() {
        eprintln!("[panes] {info:08x} {:<16} not drawn: past the 16:9 edge", pane_name(mem, pane));
    }
    mem.w32(pane, NULL_PANE_VTABLE);
    orig_fn_8000c53c(c);
    mem.w32(pane, class);
}

/// A pane's name, for tracing.
fn pane_name(mem: Mem, pane: u32) -> String {
    (0..16).map(|i| mem.r8(pane + PANE_NAME + i)).take_while(|&b| b != 0).map(char::from).collect()
}

/// A pane's left and right edges in the layout's view, as last laid out.
fn pane_across(mem: Mem, pane: u32) -> (f32, f32) {
    let m = pane + PANE_GLOBAL_MATRIX;
    let size = (mem.rf32(pane + PANE_WIDTH), mem.rf32(pane + PANE_WIDTH + 4));
    drawn_across(size, mem.r8(pane + PANE_BASE_POSITION), [mem.rf32(m), mem.rf32(m + 4), 0.0, mem.rf32(m + 12)])
}

/// Prints where a pane landed.
fn trace_pane(mem: Mem, pane: u32, info: u32, anchored: bool) {
    let name = pane_name(mem, pane);
    let (w, h) = (mem.rf32(pane + PANE_WIDTH), mem.rf32(pane + PANE_WIDTH + 4));
    let (left, right) = pane_across(mem, pane);
    let flags = mem.r8(pane + PANE_FLAGS);
    eprintln!(
        "[panes] {info:08x} {name:<16} vt {:08x} flags {flags:02x}{} size {w:.0}x{h:.0} x {left:.1}..{right:.1}",
        mem.r32(pane),
        if anchored { " anchored" } else { "" },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_follow_the_aspect_ratio() {
        assert_eq!(layout_width(16.0 / 9.0), 832);
        assert_eq!(layout_width(32.0 / 9.0), 1664);
        assert_eq!(layout_width(4.0 / 3.0), 608);
        assert_eq!(layout_width(5.0 / 4.0), 608);
        assert_eq!(layout_width(f64::NAN), 832);
    }

    #[test]
    fn the_hud_keeps_the_consoles_shape_at_16_9() {
        assert!((hud_narrowing(832) - 0.75).abs() < 1e-6);
        assert!((hud_narrowing(1664) - 0.375).abs() < 1e-6);
    }

    #[test]
    fn backdrops_reach_the_edges() {
        for units in [810.0f32, 811.0, 832.0] {
            let drawn = units * hud_narrowing(1664);
            let spans = drawn * backdrop_stretch(drawn, 2.0);
            assert!(spans >= 608.0, "{units} wide spans {spans}");
        }
    }
}
