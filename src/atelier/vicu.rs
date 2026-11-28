//! Vicu, the Assistant's mascot: a vicuña portrait on a dark rounded tile, with a ring that says
//! what the Assistant is doing.
//!
//! Everything about drawing Vicu lives here: the embedded artwork and its textures, the choice
//! of artwork by size, the ears' pivots, the state rings and their animation, and the system's
//! "reduce motion" setting. The Assistant's window and toolbar button only say where Vicu goes
//! and in which state (`assistant_ui.rs`).
//!
//! Artwork (`assets/branding/vicu/`, remade by the scripts in its `source/` folder):
//! - `vicu-corte-96.png`: the two-tone cut (paper and ink), pre-rasterised from
//!   `source/vicu-corte.svg`, for 16–32 px;
//! - `vicu-grabado.png`: the engraving in one layer, for the sizes in between;
//! - `vicu-cabeza.png`, `vicu-oreja-izq.png`, `vicu-oreja-der.png`: the same engraving in three
//!   layers of one frame, from 64 px, so the ears can turn on their pivots.
//!
//! States: idle has no ring and asks for no repaint; thinking (waiting for the model) breathes
//! a thin fuchsia ring and, large, flicks the far ear; working (a tool or a simulation runs)
//! runs a fuchsia stitch round the tile; waiting for the person is a still amber ring with the
//! ears up. With the system's "reduce motion" everything stands still, the rings still tell the
//! state, and nothing asks for repaints.
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use std::time::Duration;

/// What the Assistant is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AssistantState {
    Idle,
    /// Waiting for the model's answer.
    Thinking,
    /// Running a step in the project: a tool, a simulation.
    Working,
    /// Waiting for the person: paused for a review, or asking to be let do something.
    Waiting,
}

impl AssistantState {
    /// The state from what the Assistant has under way: `waiting` for the person comes first,
    /// then a step that runs (`step_running`) while the turn goes on (`busy`).
    pub(super) fn from_activity(waiting: bool, busy: bool, step_running: bool) -> Self {
        if waiting {
            Self::Waiting
        } else if busy && step_running {
            Self::Working
        } else if busy {
            Self::Thinking
        } else {
            Self::Idle
        }
    }

    /// Anything but idle: the toolbar's dot shows.
    pub(super) fn active(self) -> bool {
        self != Self::Idle
    }

    /// Whether this state moves (when motion is allowed).
    pub(super) fn animated(self) -> bool {
        matches!(self, Self::Thinking | Self::Working)
    }
}

/// The tile behind the portrait.
pub(super) const TILE: Color32 = Color32::from_rgb(0x1f, 0x20, 0x23);
/// The tile's corners, as a share of its side (the app icon's).
pub(super) const CORNER_SHARE: f32 = 0.22;
/// FashionCraft's fuchsia, for thinking and working, on dark and light panels alike: the ring
/// sits on Vicu's own dark tile.
pub(super) const FUCHSIA: Color32 = Color32::from_rgb(0xdd, 0x2c, 0xce);
/// Amber, for waiting for the person.
pub(super) const AMBER: Color32 = Color32::from_rgb(0xf0, 0xa8, 0x30);

/// Seconds of one breath of the thinking ring.
pub(super) const BREATH_PERIOD: f64 = 2.6;
/// Seconds between two flicks of the far ear while thinking.
pub(super) const EAR_FLICK_PERIOD: f64 = 4.2;
/// Seconds one flick lasts, at the start of its period.
const EAR_FLICK_LENGTH: f64 = 0.5;
/// The flick's largest turn, in degrees (back, so negative).
const EAR_FLICK_DEGREES: f32 = -7.;
/// Seconds for the working stitch to advance one dash and one gap.
pub(super) const STITCH_PERIOD: f64 = 1.4;
/// The stitch's dash and gap, in units of [`Ring::unit`].
pub(super) const STITCH_DASH: f32 = 3.;
pub(super) const STITCH_GAP: f32 = 2.;
/// Both ears turn this much while waiting for the person, in degrees (clockwise on screen,
/// towards the face).
pub(super) const WAITING_EAR_DEGREES: f32 = 6.;

/// The ears' pivots, as shares of the artwork's square (x right, y down).
pub(super) const LEFT_EAR_PIVOT: Vec2 = Vec2::new(0.276, 0.488);
pub(super) const RIGHT_EAR_PIVOT: Vec2 = Vec2::new(0.641, 0.39);

/// Up to this side the two-tone cut is drawn; from [`LAYERED_FROM`] the engraving in three
/// layers; between, the engraving in one.
pub(super) const CUT_UP_TO: f32 = 32.;
pub(super) const LAYERED_FROM: f32 = 64.;

/// Which artwork a side in points uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Art {
    Cut,
    Engraving,
    Layered,
}

pub(super) fn art_for(side: f32) -> Art {
    if side <= CUT_UP_TO {
        Art::Cut
    } else if side < LAYERED_FROM {
        Art::Engraving
    } else {
        Art::Layered
    }
}

/// The embedded artwork, by texture name.
pub(super) const ASSETS: [(&str, &[u8]); 5] = [
    (
        "vicu-corte-96",
        include_bytes!("../../assets/branding/vicu/vicu-corte-96.png"),
    ),
    (
        "vicu-grabado",
        include_bytes!("../../assets/branding/vicu/vicu-grabado.png"),
    ),
    (
        "vicu-cabeza",
        include_bytes!("../../assets/branding/vicu/vicu-cabeza.png"),
    ),
    (
        "vicu-oreja-izq",
        include_bytes!("../../assets/branding/vicu/vicu-oreja-izq.png"),
    ),
    (
        "vicu-oreja-der",
        include_bytes!("../../assets/branding/vicu/vicu-oreja-der.png"),
    ),
];

/// A PNG as an egui image; none when it does not decode.
pub(super) fn decode(bytes: &[u8]) -> Option<egui::ColorImage> {
    let image = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(
        size,
        image.as_raw(),
    ))
}

/// The embedded artwork's texture, loaded once per window and kept in egui's memory.
fn texture(ctx: &egui::Context, name: &'static str) -> Option<egui::TextureHandle> {
    let id = egui::Id::new(("vicu.texture", name));
    if let Some(handle) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(handle);
    }
    let bytes = ASSETS.iter().find(|(n, _)| *n == name)?.1;
    let image = decode(bytes)?;
    // Mipmaps: the 384 px engraving is shown at a sixth of that and less, and its fine
    // hatching would shimmer without them.
    let options = egui::TextureOptions {
        mipmap_mode: Some(egui::TextureFilter::Linear),
        ..egui::TextureOptions::LINEAR
    };
    let handle = ctx.load_texture(format!("vicu/{name}"), image, options);
    ctx.data_mut(|d| d.insert_temp(id, handle.clone()));
    Some(handle)
}

/// A state ring round a tile: its centre line's rectangle and corner, and its stroke.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Ring {
    pub rect: Rect,
    pub corner: f32,
    pub width: f32,
    /// The stitch's unit: dashes and gaps are multiples of it.
    pub unit: f32,
}

/// The tile's corner radius for a tile `side` points wide.
pub(super) fn tile_corner(side: f32) -> f32 {
    side * CORNER_SHARE
}

/// The ring round a tile: a gap off its edge, the same rounded shape grown by that much.
pub(super) fn ring_for(tile: Rect) -> Ring {
    let side = tile.width().min(tile.height());
    let width = (side * 0.045).clamp(1.25, 3.);
    let gap = (side * 0.06).clamp(1.5, 5.);
    let grow = gap + width / 2.;
    Ring {
        rect: tile.expand(grow),
        corner: tile_corner(side) + grow,
        width,
        unit: (side / 32.).clamp(1., 2.5),
    }
}

/// How far a ring reaches past its tile: the room to keep round Vicu so it never moves when
/// a ring comes or goes.
pub(super) fn ring_margin(side: f32) -> f32 {
    let tile = Rect::from_min_size(Pos2::ZERO, Vec2::splat(side));
    let ring = ring_for(tile);
    ring.rect.max.x + ring.width / 2. - side
}

/// A closed path along a rounded rectangle, clockwise from the top edge's left end; each
/// corner in `steps` segments. The last point repeats the first.
pub(super) fn rounded_path(rect: Rect, corner: f32, steps: usize) -> Vec<Pos2> {
    let r = corner
        .min(rect.width() / 2.)
        .min(rect.height() / 2.)
        .max(0.);
    let steps = steps.max(1);
    let centres = [
        (Pos2::new(rect.max.x - r, rect.min.y + r), -90f32),
        (Pos2::new(rect.max.x - r, rect.max.y - r), 0.),
        (Pos2::new(rect.min.x + r, rect.max.y - r), 90.),
        (Pos2::new(rect.min.x + r, rect.min.y + r), 180.),
    ];
    let mut path = vec![Pos2::new(rect.min.x + r, rect.min.y)];
    for (centre, from) in centres {
        for k in 0..=steps {
            let a = (from + 90. * k as f32 / steps as f32).to_radians();
            path.push(centre + r * Vec2::new(a.cos(), a.sin()));
        }
    }
    path.push(path[0]);
    path
}

/// The length of a path.
#[cfg(test)]
pub(super) fn path_length(path: &[Pos2]) -> f32 {
    path.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// A path cut into dashes `dash` long with `gap` between them, the pattern shifted `offset`
/// along the path (a growing offset makes it advance).
pub(super) fn dashes(path: &[Pos2], dash: f32, gap: f32, offset: f32) -> Vec<Vec<Pos2>> {
    let period = dash + gap;
    if path.len() < 2 || dash <= 0. || period <= 0. {
        return Vec::new();
    }
    // Where along the pattern the path starts: `offset` ahead means the pattern started
    // `offset` before.
    let mut phase = (-offset).rem_euclid(period);
    let mut out: Vec<Vec<Pos2>> = Vec::new();
    let mut drawing = phase < dash;
    if drawing {
        out.push(vec![path[0]]);
    }
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        let length = a.distance(b);
        let mut at = 0.;
        while at < length {
            let edge = if drawing { dash } else { period };
            let left = edge - phase;
            if at + left > length {
                phase += length - at;
                at = length;
            } else {
                at += left;
                let p = a + (b - a) * (at / length);
                if drawing {
                    if let Some(last) = out.last_mut() {
                        last.push(p);
                    }
                    phase = dash;
                } else {
                    out.push(vec![p]);
                    phase = 0.;
                }
                drawing = !drawing;
            }
        }
        if drawing && let Some(last) = out.last_mut() {
            last.push(b);
        }
    }
    // A dash begun exactly at the path's end has no length.
    out.retain(|d| d.windows(2).any(|w| w[0] != w[1]));
    out
}

/// The thinking ring's opacity at `time` seconds: it breathes between 0.45 and 1 once every
/// [`BREATH_PERIOD`]; still and whole with reduced motion.
pub(super) fn breath(time: f64, reduce_motion: bool) -> f32 {
    if reduce_motion {
        return 1.;
    }
    let phase = (time / BREATH_PERIOD).fract() * std::f64::consts::TAU;
    (0.45 + 0.55 * (0.5 - 0.5 * phase.cos())) as f32
}

/// How far the working stitch has advanced at `time` seconds, in points: a dash and a gap per
/// [`STITCH_PERIOD`]; none with reduced motion.
pub(super) fn stitch_offset(time: f64, unit: f32, reduce_motion: bool) -> f32 {
    if reduce_motion {
        return 0.;
    }
    (time / STITCH_PERIOD).fract() as f32 * (STITCH_DASH + STITCH_GAP) * unit
}

/// The ears' turns in degrees (left, right), clockwise on screen. Waiting raises both;
/// thinking flicks the far ear (the right one, behind the forehead) back once every
/// [`EAR_FLICK_PERIOD`], unless motion is reduced.
pub(super) fn ear_angles(state: AssistantState, time: f64, reduce_motion: bool) -> (f32, f32) {
    match state {
        AssistantState::Waiting => (WAITING_EAR_DEGREES, WAITING_EAR_DEGREES),
        AssistantState::Thinking if !reduce_motion => {
            let t = time.rem_euclid(EAR_FLICK_PERIOD);
            let flick = if t < EAR_FLICK_LENGTH {
                (std::f64::consts::PI * t / EAR_FLICK_LENGTH).sin() as f32
            } else {
                0.
            };
            (0., EAR_FLICK_DEGREES * flick)
        }
        _ => (0., 0.),
    }
}

/// When to draw again for this state: never while still (idle, waiting, or any state with
/// reduced motion), about 30 times a second while a ring moves.
pub(super) fn repaint_after(state: AssistantState, reduce_motion: bool) -> Option<Duration> {
    (state.animated() && !reduce_motion).then_some(Duration::from_millis(33))
}

/// Whether the system asks for reduced motion (macOS: Accessibility › Display › Reduce
/// motion; Windows: "Show animations in Windows" off; GNOME: animations off).
/// `FASHIONCRAFT_REDUCE_MOTION=1` or `=0` overrides it. Read again every two seconds (once a
/// session on Linux, where it takes a command).
pub(super) fn reduce_motion() -> bool {
    use std::sync::Mutex;
    use std::time::Instant;
    static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    if let Some(forced) = std::env::var("FASHIONCRAFT_REDUCE_MOTION")
        .ok()
        .and_then(|v| parse_switch(&v))
    {
        return forced;
    }
    let Ok(mut last) = LAST.lock() else {
        return false;
    };
    match *last {
        Some((at, reduce)) if at.elapsed() < Duration::from_secs(2) => reduce,
        _ => {
            let reduce = system_reduce_motion();
            *last = Some((Instant::now(), reduce));
            reduce
        }
    }
}

/// "1", "true", "on", "yes" are on; "0", "false", "off", "no" off; anything else says nothing.
pub(super) fn parse_switch(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "on" | "yes" => Some(true),
        "0" | "false" | "off" | "no" => Some(false),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
fn system_reduce_motion() -> bool {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    // SAFETY: NSWorkspace's shared instance always exists in an AppKit process, and
    // accessibilityDisplayShouldReduceMotion is a read-only BOOL property (macOS 10.12+).
    unsafe {
        let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        if workspace.is_null() {
            return false;
        }
        msg_send![workspace, accessibilityDisplayShouldReduceMotion]
    }
}

#[cfg(windows)]
fn system_reduce_motion() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(
            action: u32,
            param: u32,
            value: *mut core::ffi::c_void,
            win_ini: u32,
        ) -> i32;
    }
    const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
    let mut animations: i32 = 1;
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL to the pointer it is given.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut animations as *mut i32).cast(),
            0,
        )
    };
    ok != 0 && animations == 0
}

#[cfg(not(any(target_os = "macos", windows)))]
fn system_reduce_motion() -> bool {
    static GNOME: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *GNOME.get_or_init(|| {
        std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "enable-animations"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .is_some_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "false")
    })
}

/// Draws Vicu's tile with its artwork in `tile`, ears turned by `ears` (degrees, left and
/// right; used by the layered artwork only).
pub(super) fn paint_tile(ui: &egui::Ui, tile: Rect, ears: (f32, f32)) {
    let side = tile.width().min(tile.height());
    let corner = tile_corner(side).round().clamp(0., 255.) as u8;
    let painter = ui.painter();
    painter.rect_filled(tile, corner, TILE);
    let ctx = ui.ctx();
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.));
    // The neck runs off the tile's bottom: the artwork is filled into the tile's own rounded
    // shape, so it never shows past the corners.
    let rounded = |name: &'static str| {
        if let Some(t) = texture(ctx, name) {
            painter.add(
                egui::epaint::RectShape::filled(tile, corner, Color32::WHITE)
                    .with_texture(t.id(), uv),
            );
        }
    };
    match art_for(side) {
        Art::Cut => rounded("vicu-corte-96"),
        Art::Engraving => rounded("vicu-grabado"),
        Art::Layered => {
            rounded("vicu-cabeza");
            // The ears are at the top, between the corners; the tile's square bounds them.
            let painter = painter.with_clip_rect(painter.clip_rect().intersect(tile));
            for (name, pivot, degrees) in [
                ("vicu-oreja-izq", LEFT_EAR_PIVOT, ears.0),
                ("vicu-oreja-der", RIGHT_EAR_PIVOT, ears.1),
            ] {
                let Some(t) = texture(ctx, name) else {
                    continue;
                };
                let mut mesh = egui::Mesh::with_texture(t.id());
                mesh.add_rect_with_uv(tile, uv, Color32::WHITE);
                if degrees != 0. {
                    mesh.rotate(
                        egui::emath::Rot2::from_angle(degrees.to_radians()),
                        ear_pivot(tile, pivot),
                    );
                }
                painter.add(mesh);
            }
        }
    }
}

/// An ear's pivot in a tile, from its share of the square.
pub(super) fn ear_pivot(tile: Rect, share: Vec2) -> Pos2 {
    tile.min + share * tile.size()
}

/// Draws a state's ring round `tile` at `time` seconds. Idle has none.
pub(super) fn paint_ring(
    painter: &egui::Painter,
    tile: Rect,
    state: AssistantState,
    time: f64,
    reduce_motion: bool,
) {
    let ring = ring_for(tile);
    let path = || rounded_path(ring.rect, ring.corner, 8);
    match state {
        AssistantState::Idle => {}
        AssistantState::Thinking => {
            let colour = FUCHSIA.gamma_multiply(breath(time, reduce_motion));
            painter.add(egui::Shape::line(
                path(),
                egui::Stroke::new(ring.width * 0.8, colour),
            ));
        }
        AssistantState::Working => {
            let offset = stitch_offset(time, ring.unit, reduce_motion);
            let stroke = egui::Stroke::new(ring.width, FUCHSIA);
            for dash in dashes(
                &path(),
                STITCH_DASH * ring.unit,
                STITCH_GAP * ring.unit,
                offset,
            ) {
                painter.add(egui::Shape::line(dash, stroke));
            }
        }
        AssistantState::Waiting => {
            painter.add(egui::Shape::line(
                path(),
                egui::Stroke::new(ring.width, AMBER),
            ));
        }
    }
}

/// Vicu `side` points wide in `state`, with room round it for the ring (so it never moves
/// when a ring comes or goes). Asks for repaints only while a ring moves and motion is
/// allowed.
pub(super) fn show(ui: &mut egui::Ui, side: f32, state: AssistantState) -> egui::Response {
    show_with(ui, side, state, reduce_motion())
}

/// [`show`] with the system's "reduce motion" given.
fn show_with(ui: &mut egui::Ui, side: f32, state: AssistantState, reduce: bool) -> egui::Response {
    let margin = ring_margin(side);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::splat(side + 2. * margin), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        let time = if reduce { 0. } else { ui.input(|i| i.time) };
        let tile = Rect::from_center_size(rect.center(), Vec2::splat(side));
        paint_tile(ui, tile, ear_angles(state, time, reduce));
        paint_ring(ui.painter(), tile, state, time, reduce);
        if let Some(after) = repaint_after(state, reduce) {
            ui.ctx().request_repaint_after(after);
        }
    }
    response
}

/// The toolbar's Vicu in `icon`: the tile alone, and a dot on its top right corner while the
/// Assistant is active and its window closed (fuchsia thinking or working, amber waiting).
/// Never animated, so the toolbar asks for no repaints.
pub(super) fn paint_toolbar_icon(
    ui: &egui::Ui,
    icon: Rect,
    state: AssistantState,
    open: bool,
    rim: Color32,
) {
    paint_tile(ui, icon, ear_angles(AssistantState::Idle, 0., true));
    if let Some(colour) = toolbar_dot(state, open) {
        ui.painter()
            .circle(icon.right_top(), 4., colour, egui::Stroke::new(1.5, rim));
    }
}

/// The toolbar dot's colour: none while idle or with the window open.
pub(super) fn toolbar_dot(state: AssistantState, open: bool) -> Option<Color32> {
    match state {
        _ if open || !state.active() => None,
        AssistantState::Idle => None,
        AssistantState::Thinking | AssistantState::Working => Some(FUCHSIA),
        AssistantState::Waiting => Some(AMBER),
    }
}

/// The state a turn's Vicu shows: only the turn in progress shows the Assistant's state;
/// earlier turns are idle.
pub(super) fn turn_state(current: bool, state: AssistantState) -> AssistantState {
    if current { state } else { AssistantState::Idle }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn states_come_from_what_is_under_way() {
        use AssistantState::*;
        assert_eq!(AssistantState::from_activity(false, false, false), Idle);
        assert_eq!(AssistantState::from_activity(false, true, false), Thinking);
        assert_eq!(AssistantState::from_activity(false, true, true), Working);
        // Waiting for the person wins over a step that waits for its permission.
        assert_eq!(AssistantState::from_activity(true, true, true), Waiting);
        assert_eq!(AssistantState::from_activity(true, false, false), Waiting);
        // A step left without an outcome once the turn ended is not work.
        assert_eq!(AssistantState::from_activity(false, false, true), Idle);
        assert!(!Idle.active() && Thinking.active() && Working.active() && Waiting.active());
        assert!(Thinking.animated() && Working.animated());
        assert!(!Idle.animated() && !Waiting.animated());
    }

    #[test]
    fn only_the_turn_in_progress_shows_the_state() {
        use AssistantState::*;
        for state in [Idle, Thinking, Working, Waiting] {
            assert_eq!(turn_state(true, state), state);
            assert_eq!(turn_state(false, state), Idle);
        }
    }

    #[test]
    fn the_toolbar_dot_shows_only_closed_and_active() {
        use AssistantState::*;
        assert_eq!(toolbar_dot(Idle, false), None);
        assert_eq!(toolbar_dot(Thinking, false), Some(FUCHSIA));
        assert_eq!(toolbar_dot(Working, false), Some(FUCHSIA));
        assert_eq!(toolbar_dot(Waiting, false), Some(AMBER));
        for state in [Idle, Thinking, Working, Waiting] {
            assert_eq!(toolbar_dot(state, true), None);
        }
    }

    #[test]
    fn the_artwork_follows_the_size() {
        for side in [16., 20., 24., 32.] {
            assert_eq!(art_for(side), Art::Cut, "{side}");
        }
        for side in [33., 48., 63.9] {
            assert_eq!(art_for(side), Art::Engraving, "{side}");
        }
        for side in [64., 96., 160.] {
            assert_eq!(art_for(side), Art::Layered, "{side}");
        }
    }

    #[test]
    fn the_embedded_artwork_decodes_square_with_alpha() {
        for (name, bytes) in ASSETS {
            let image = decode(bytes).unwrap_or_else(|| panic!("{name} does not decode"));
            let [w, h] = image.size;
            assert_eq!(w, h, "{name} is not square");
            let expected = if name == "vicu-corte-96" { 96 } else { 384 };
            assert_eq!(w, expected, "{name}");
            // Transparent somewhere (round the portrait) and opaque somewhere (the portrait).
            assert!(image.pixels.iter().any(|p| p.a() == 0), "{name}");
            assert!(image.pixels.iter().any(|p| p.a() == 255), "{name}");
        }
        assert!(decode(b"not a png").is_none());
    }

    #[test]
    fn the_layers_share_one_frame_with_the_single_engraving() {
        // Head and ears laid over each other cover what the single engraving covers.
        let alpha = |name: &str| -> Vec<u8> {
            let bytes = ASSETS.iter().find(|(n, _)| *n == name).unwrap().1;
            decode(bytes)
                .unwrap()
                .pixels
                .iter()
                .map(|p| p.a())
                .collect()
        };
        let whole = alpha("vicu-grabado");
        let layers = [
            alpha("vicu-cabeza"),
            alpha("vicu-oreja-izq"),
            alpha("vicu-oreja-der"),
        ];
        let mut missing = 0;
        for (k, &a) in whole.iter().enumerate() {
            let covered = layers.iter().map(|l| l[k]).max().unwrap();
            if a > 200 && covered < 80 {
                missing += 1;
            }
        }
        assert!(missing < whole.len() / 1000, "{missing} pixels uncovered");
    }

    #[test]
    fn the_ears_pivot_on_their_measured_points() {
        let tile = Rect::from_min_size(Pos2::new(10., 20.), Vec2::splat(100.));
        let left = ear_pivot(tile, LEFT_EAR_PIVOT);
        let right = ear_pivot(tile, RIGHT_EAR_PIVOT);
        assert!((left.x - 37.6).abs() < 1e-4 && (left.y - 68.8).abs() < 1e-4);
        assert!((right.x - 74.1).abs() < 1e-4 && (right.y - 59.).abs() < 1e-4);
        // Turning the ear's layer about its pivot keeps every corner as far from the pivot,
        // and turns it by the angle asked.
        let mut mesh = egui::Mesh::default();
        mesh.add_colored_rect(tile, Color32::WHITE);
        let before: Vec<Pos2> = mesh.vertices.iter().map(|v| v.pos).collect();
        let angle = WAITING_EAR_DEGREES.to_radians();
        mesh.rotate(egui::emath::Rot2::from_angle(angle), left);
        for (a, v) in before.iter().zip(&mesh.vertices) {
            assert!((a.distance(left) - v.pos.distance(left)).abs() < 1e-3);
            let turned = (v.pos - left).angle() - (*a - left).angle();
            let turned = (turned + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            assert!((turned - angle).abs() < 1e-4);
        }
    }

    #[test]
    fn the_ears_rise_while_waiting_and_the_far_one_flicks_while_thinking() {
        use AssistantState::*;
        assert_eq!(ear_angles(Waiting, 1.3, false), (6., 6.));
        assert_eq!(ear_angles(Waiting, 1.3, true), (6., 6.));
        assert_eq!(ear_angles(Idle, 0.25, false), (0., 0.));
        assert_eq!(ear_angles(Working, 0.25, false), (0., 0.));
        // Halfway through the flick the far ear is furthest back; the near one never moves.
        let (near, far) = ear_angles(Thinking, 0.25, false);
        assert_eq!(near, 0.);
        assert!((far - EAR_FLICK_DEGREES).abs() < 1e-4);
        // Still between flicks, and again one period later.
        assert_eq!(ear_angles(Thinking, 2., false), (0., 0.));
        let (_, again) = ear_angles(Thinking, EAR_FLICK_PERIOD + 0.25, false);
        assert!((again - EAR_FLICK_DEGREES).abs() < 1e-3);
        // Reduced motion: no flick.
        assert_eq!(ear_angles(Thinking, 0.25, true), (0., 0.));
    }

    #[test]
    fn the_ring_surrounds_the_tile_with_a_gap() {
        for side in [16., 24., 96.] {
            let tile = Rect::from_min_size(Pos2::new(5., 7.), Vec2::splat(side));
            let ring = ring_for(tile);
            let inner = ring.rect.min.x - ring.width / 2.;
            assert!(inner < tile.min.x, "{side}: the ring overlaps the tile");
            assert!(ring.corner > tile_corner(side));
            assert!((ring.rect.center() - tile.center()).length() < 1e-4);
            // The room kept round Vicu holds the whole ring.
            let margin = ring_margin(side);
            assert!(
                tile.expand(margin)
                    .contains_rect(ring.rect.expand(ring.width / 2.))
            );
        }
        assert!((tile_corner(100.) - 22.).abs() < 1e-4);
    }

    #[test]
    fn the_rounded_path_closes_and_has_the_rounded_rectangle_s_length() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(40., 40.));
        let r = 8.;
        let path = rounded_path(rect, r, 64);
        assert_eq!(path.first(), path.last());
        let exact = 4. * (40. - 2. * r) + std::f32::consts::TAU * r;
        assert!((path_length(&path) - exact).abs() < 0.05);
        for p in &path {
            assert!(rect.expand(1e-3).contains(*p));
        }
    }

    #[test]
    fn the_stitch_is_three_on_two_off_and_advances() {
        let path = [Pos2::new(0., 0.), Pos2::new(50., 0.)];
        let at_rest = dashes(&path, 3., 2., 0.);
        assert_eq!(at_rest.len(), 10);
        for d in &at_rest {
            assert!((path_length(d) - 3.).abs() < 1e-4);
        }
        assert_eq!(at_rest[0][0], Pos2::new(0., 0.));
        assert_eq!(at_rest[1][0], Pos2::new(5., 0.));
        // Advanced by one point, every dash starts one point further on.
        let advanced = dashes(&path, 3., 2., 1.);
        assert_eq!(advanced[0][0], Pos2::new(1., 0.));
        assert_eq!(advanced[1][0], Pos2::new(6., 0.));
        // A dash crossing a corner of the path keeps its length.
        let corner = [Pos2::new(0., 0.), Pos2::new(4., 0.), Pos2::new(4., 10.)];
        let first = &dashes(&corner, 6., 2., 0.)[0];
        assert!((path_length(first) - 6.).abs() < 1e-4);
        // One period later the stitch looks the same.
        let a = stitch_offset(0.3, 1., false);
        let b = stitch_offset(0.3 + STITCH_PERIOD, 1., false);
        assert!((a - b).abs() < 1e-3);
        assert!((stitch_offset(STITCH_PERIOD * 0.5, 2., false) - 5.).abs() < 1e-3);
        assert_eq!(stitch_offset(0.7, 1., true), 0.);
    }

    #[test]
    fn the_thinking_ring_breathes_every_two_point_six_seconds() {
        assert!((breath(0., false) - 0.45).abs() < 1e-4);
        assert!((breath(BREATH_PERIOD / 2., false) - 1.).abs() < 1e-4);
        assert!((breath(0.7, false) - breath(0.7 + BREATH_PERIOD, false)).abs() < 1e-4);
        for k in 0..50 {
            let b = breath(k as f64 * 0.1, false);
            assert!((0.45..=1.).contains(&b));
        }
    }

    #[test]
    fn reduced_motion_stills_everything_and_asks_for_no_repaints() {
        use AssistantState::*;
        for state in [Idle, Thinking, Working, Waiting] {
            assert_eq!(repaint_after(state, true), None, "{state:?}");
        }
        assert_eq!(repaint_after(Idle, false), None);
        assert_eq!(repaint_after(Waiting, false), None);
        assert!(repaint_after(Thinking, false).is_some());
        assert!(repaint_after(Working, false).is_some());
        // Still, the ring is whole and the stitch stands where it starts.
        assert_eq!(breath(1.1, true), 1.);
        assert_eq!(stitch_offset(1.1, 1., true), 0.);
        assert_eq!(parse_switch(" ON "), Some(true));
        assert_eq!(parse_switch("0"), Some(false));
        assert_eq!(parse_switch("maybe"), None);
    }

    /// One headless frame with Vicu in `state`; how long until egui wants the next one.
    fn frame_delay(
        ctx: &egui::Context,
        state: AssistantState,
        side: f32,
        reduce: bool,
    ) -> Duration {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            show_with(ui, side, state, reduce);
        });
        // No renderer here takes the textures.
        output.textures_delta.clear();
        output.viewport_output[&egui::ViewportId::ROOT].repaint_delay
    }

    #[test]
    fn idle_and_waiting_vicu_ask_for_no_repaint_and_moving_rings_do() {
        use AssistantState::*;
        let ctx = egui::Context::default();
        // The first frames settle egui's own layout; then the state alone decides.
        for _ in 0..3 {
            frame_delay(&ctx, Idle, 96., false);
        }
        for side in [24., 48., 96.] {
            assert_eq!(frame_delay(&ctx, Idle, side, false), Duration::MAX);
            assert_eq!(frame_delay(&ctx, Waiting, side, false), Duration::MAX);
            for state in [Thinking, Working] {
                assert!(frame_delay(&ctx, state, side, false) <= Duration::from_millis(33));
                assert_eq!(frame_delay(&ctx, state, side, true), Duration::MAX);
            }
        }
    }
}
