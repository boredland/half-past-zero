//! How much work goes into the picture. Three levels, each a player can pick in the options;
//! Automatic, the default, watches how long frames take in a match and steps down while they take
//! too long, and up again when there is room (`Auto`), after Babylon.js's scene optimizer, which
//! gives up what is missed least first. Only the picture changes, never the sim.
//!
//! The last thing given up is sharpness: `fit_screen` has the battlefield drawn into a smaller
//! picture and laid under the HUD, which stays as sharp as the screen.

use bevy::asset::RenderAssetUsages;
use bevy::camera::{ImageRenderTarget, RenderTarget};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::ui::{IsDefaultUiCamera, UiTargetCamera};

use crate::look::Battlefield;
use crate::settings::{Quality, Settings};

/// What is drawn now: what the player picked, or where Automatic is.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Level {
    #[default]
    High,
    /// Fewer puffs, the plainer models from nearer by, coarser shadows, and on a screen finer
    /// than most a battlefield somewhat coarser than it.
    Medium,
    /// Fewer puffs still, and the battlefield at down to half the screen's height and width.
    Low,
}

impl Level {
    const ALL: [Level; 3] = [Level::High, Level::Medium, Level::Low];

    /// How many of the ambient effects' puffs there may be at once.
    pub fn puffs(self) -> usize {
        crate::fx::AMBIENT_PUFFS / [1, 2, 4][self as usize]
    }

    /// How far out the plainer models take over, as a share of where they do at High: at Medium
    /// the default view has them, at Low all but the closest.
    pub fn detail(self) -> f32 {
        [1.0, 0.7, 0.5][self as usize]
    }

    /// The sun's shadow map is this many times smaller.
    pub fn shadows(self) -> usize {
        [1, 2, 2][self as usize]
    }

    /// How large the battlefield is drawn on a screen of `size` pixels, `scale` of them to a
    /// logical one: a share of it, but no coarser than the logical pixels, nor than what looks
    /// sharp enough on a desk.
    fn screen(self, size: UVec2, scale: f32) -> UVec2 {
        let (share, enough) = [(1.0, 0.0), (0.75, 1080.0), (0.5, 720.0)][self as usize];
        let height = size.y as f32;
        let least = (height / scale).min(enough);
        let share = (least / height).max(share);
        if share >= 1.0 { size } else { (size.as_vec2() * share).round().as_uvec2().max(UVec2::ONE) }
    }
}

/// Frames are judged this many seconds at a time, and at least this many of them.
const WINDOW: (f32, usize) = (2.0, 8);
/// So many such spells in a row must be slow before the level drops.
const SLOW: u32 = 2;
/// Seconds left out at the start of a match, and after a change of level, a menu or a break.
const SETTLE: (f32, f32) = (5.0, 1.0);
/// A frame longer than this is a break (a hidden tab, a sleeping machine).
const BREAK: f32 = 2.0;
/// Frames may take this long: 45 a second.
const TARGET: f32 = 1.0 / 45.0;
/// Or, on a display that shows fewer, this many times its own pace.
const SLACK: f32 = 1.25;
/// The slowest pace a display is believed to have.
const SLOWEST: f32 = 1.0 / 24.0;
/// A lower level that takes more than this share of the time didn't help.
const GAIN: f32 = 0.9;
/// Seconds of smooth play before a higher level is tried again, and how many times longer each
/// time it turned out too much.
const PATIENCE: (f32, f32) = (30.0, 4.0);
/// Seconds without another way down once one was in vain, and how many times longer each time.
const REST: (f32, f32) = (60.0, 4.0);

/// Where Automatic is and what it has seen. It knows nothing but how long frames took.
#[derive(Resource, Debug)]
pub struct Auto {
    level: Level,
    /// How long the display shows a frame, in seconds: what the page measured before the game ran
    /// (`platform::pace`), or less if frames came faster.
    display: f32,
    /// The pace that no level improved on: something else holds the game up, and lowering the
    /// picture for it would be in vain.
    floor: f32,
    /// Seconds left before the next way down, and how long that takes after the next in vain.
    rest: (f32, f32),
    frames: Vec<f32>,
    secs: f32,
    settle: f32,
    slow: u32,
    smooth: f32,
    patience: f32,
    /// A higher level was tried, and nothing has gone wrong since.
    climbed: bool,
    /// The level the present way down began at, and how long a frame took there.
    from: Option<(Level, f32)>,
}

impl Auto {
    /// `display`: how long the display shows a frame, if that is known.
    pub fn new(display: Option<f32>) -> Auto {
        Auto {
            level: Level::High,
            display: display.filter(|d| *d > 0.0).map_or(1.0 / 60.0, |d| d.min(SLOWEST)),
            floor: 0.0,
            rest: (0.0, REST.0),
            frames: Vec::new(),
            secs: 0.0,
            settle: SETTLE.0,
            slow: 0,
            smooth: 0.0,
            patience: PATIENCE.0,
            climbed: false,
            from: None,
        }
    }

    /// Forgets the frames under judgement, and leaves out the next `settle` seconds.
    fn pause(&mut self, settle: f32) {
        self.frames.clear();
        (self.secs, self.slow) = (0.0, 0);
        self.settle = self.settle.max(settle);
    }

    fn go(&mut self, level: Level) {
        self.level = level;
        self.smooth = 0.0;
        self.pause(SETTLE.1);
    }

    /// One frame of a match took `dt` seconds.
    fn frame(&mut self, dt: f32) {
        if dt > BREAK {
            return self.pause(SETTLE.1);
        }
        if self.settle > 0.0 {
            self.settle -= dt;
            return;
        }
        self.frames.push(dt);
        self.secs += dt;
        if self.secs < WINDOW.0 || self.frames.len() < WINDOW.1 {
            return;
        }
        let secs = std::mem::take(&mut self.secs);
        let now = typical(&mut self.frames);
        self.frames.clear();
        self.judge(now, secs);
    }

    /// Frames took `now` seconds each, for `secs` seconds.
    fn judge(&mut self, now: f32, secs: f32) {
        self.display = self.display.min(now);
        self.rest.0 -= secs;
        let i = self.level as usize;
        if now <= TARGET.max(SLACK * self.display).max(SLACK * self.floor) {
            (self.slow, self.from) = (0, None);
            // A display that waits for its next turn hides how much room there is: a frame that
            // comes in time for it may be the level's own doing.
            self.smooth = if now <= SLACK * self.display { self.smooth + secs } else { 0.0 };
            if i > 0 && self.smooth >= self.patience {
                self.climbed = true;
                self.go(Level::ALL[i - 1]);
            }
            return;
        }
        self.slow += 1;
        if self.slow < SLOW || self.rest.0 > 0.0 {
            return;
        }
        if std::mem::take(&mut self.climbed) {
            self.patience *= PATIENCE.1;
        }
        let (began, then) = *self.from.get_or_insert((self.level, now));
        if self.level != Level::Low {
            self.go(Level::ALL[i + 1]);
        } else {
            self.from = None;
            if now > GAIN * then {
                self.floor = self.floor.max(now);
                self.rest = (self.rest.1, self.rest.1 * REST.1);
                self.go(began);
            } else {
                self.slow = 0;
            }
        }
    }
}

/// How long most of `frames` took: the mean without the slowest tenth, which are hitches.
fn typical(frames: &mut [f32]) -> f32 {
    frames.sort_by(f32::total_cmp);
    let most = &frames[..frames.len() - frames.len() / 10];
    most.iter().sum::<f32>() / most.len() as f32
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Level>().insert_resource(Auto::new(crate::platform::pace())).add_systems(
        Update,
        (choose, fit_shadows, fit_screen).chain().after(crate::menu::MenuSet).before(crate::view::ViewSet),
    );
}

/// The level is the player's, or Automatic's, which looks only at a match running on the screen
/// at its own speed: not at the loading page, a menu, a film, a hidden tab or a fast-forward.
#[allow(clippy::too_many_arguments)]
fn choose(
    settings: Res<Settings>,
    mut auto: ResMut<Auto>,
    mut level: ResMut<Level>,
    time: Res<Time<Real>>,
    ui: Option<Res<crate::menu::Ui>>,
    film: Option<Res<crate::film::Showing>>,
    epoch: Option<Res<crate::menu::MatchEpoch>>,
    sim: Res<crate::sim::Sim>,
    mut seen: Local<u64>,
) {
    let epoch = epoch.map_or(0, |e| e.0);
    let watching = settings.quality == Quality::Automatic
        && crate::menu::playing(ui)
        && film.is_none()
        && sim.speed == 1
        && !crate::platform::hidden();
    if *seen != epoch {
        *seen = epoch;
        auto.pause(SETTLE.0);
    } else if watching {
        auto.frame(time.delta_secs());
    } else {
        auto.pause(SETTLE.1);
    }
    let want = match settings.quality {
        Quality::Automatic => auto.level,
        Quality::High => Level::High,
        Quality::Medium => Level::Medium,
        Quality::Low => Level::Low,
    };
    if *level != want {
        info!("picture quality: {want:?}");
        *level = want;
    }
}

/// Every scene brings the sun's shadow map in full size (`look::spawn_lights`).
fn fit_shadows(level: Res<Level>, map: Option<ResMut<bevy::light::DirectionalLightShadowMap>>) {
    let size = crate::look::SHADOW_MAP / level.shadows();
    if let Some(mut map) = map
        && map.size != size
    {
        map.size = size;
    }
}

/// The battlefield drawn smaller than the screen: the camera that lays it there, where the
/// battlefield's own drew before, and the size of its picture.
struct Smaller {
    glass: Entity,
    sheet: Entity,
    target: RenderTarget,
    /// Whether the battlefield's camera was named as the one the HUD is drawn by.
    named: bool,
    size: UVec2,
}

/// Has the battlefield's camera draw into a picture as large as the level says, and another lay
/// that over the screen, under the HUD. The picture counts as as many logical pixels as the
/// window, so points on the screen stay the same points for the camera.
#[allow(clippy::type_complexity)]
fn fit_screen(
    mut commands: Commands,
    level: Res<Level>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    headless: Option<Res<crate::hud::HeadlessScreen>>,
    mut images: ResMut<Assets<Image>>,
    mut cameras: Query<(Entity, &RenderTarget, Has<IsDefaultUiCamera>, &mut Projection), With<Battlefield>>,
    mut smaller: Local<Option<Smaller>>,
) {
    let (full, scale) = match (&headless, windows.single()) {
        (Some(h), _) => (h.0.as_uvec2(), 1.0),
        (None, Ok(w)) => (w.physical_size(), w.scale_factor()),
        _ => return,
    };
    let Ok((camera, target, named, mut projection)) = cameras.single_mut() else { return };
    if full.x == 0 || full.y == 0 {
        return;
    }
    let size = level.screen(full, scale);
    if smaller.as_ref().map_or(full, |s| s.size) == size {
        return;
    }
    // Bevy looks at a camera's target again when its projection changes.
    projection.set_changed();
    if size == full {
        let Some(s) = smaller.take() else { return };
        commands.entity(camera).insert(s.target);
        if s.named {
            commands.entity(camera).insert(IsDefaultUiCamera);
        }
        commands.entity(s.glass).despawn();
        commands.entity(s.sheet).despawn();
        return;
    }
    let mut image = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    let handle = images.add(image);
    let picture = RenderTarget::Image(ImageRenderTarget {
        handle: handle.clone(),
        scale_factor: size.y as f32 / (full.y as f32 / scale),
    });
    if let Some(s) = smaller.as_mut() {
        commands.entity(s.sheet).insert(ImageNode::new(handle));
        s.size = size;
    } else {
        let glass = commands.spawn((Camera2d, Camera { order: 1, ..default() }, Msaa::Off, target.clone())).id();
        // Drawing to an image, a camera has the HUD only by being named (`headless`).
        if named {
            commands.entity(glass).insert(IsDefaultUiCamera);
            commands.entity(camera).remove::<IsDefaultUiCamera>();
        }
        let sheet = commands
            .spawn((
                Node { position_type: PositionType::Absolute, width: percent(100), height: percent(100), ..default() },
                ImageNode::new(handle),
                GlobalZIndex(i32::MIN),
                UiTargetCamera(glass),
            ))
            .id();
        *smaller = Some(Smaller { glass, sheet, target: target.clone(), named, size });
    }
    commands.entity(camera).insert(picture);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays `secs` seconds of a machine whose frames take `cost(level, time)` seconds on a display
    /// with one every `display`, and says at which times the level changed, and to what.
    fn play(auto: &mut Auto, secs: f32, display: f32, cost: impl Fn(Level, f32) -> f32) -> Vec<(f32, Level)> {
        let (mut t, mut changes) = (0.0, Vec::new());
        while t < secs {
            let before = auto.level;
            let dt = (cost(before, t) / display - 1e-3).ceil().max(1.0) * display;
            auto.frame(dt);
            t += dt;
            if auto.level != before {
                changes.push((t, auto.level));
            }
        }
        changes
    }

    const MS: f32 = 1e-3;

    /// Displays from 24 to 144 Hz, on a machine that keeps up with them: nothing ever changes.
    #[test]
    fn a_steady_display_never_lowers_the_picture() {
        for hz in [24.0, 30.0, 40.0, 48.0, 50.0, 60.0, 75.0, 144.0] {
            let mut auto = Auto::new(Some(1.0 / hz));
            assert_eq!(play(&mut auto, 1800.0, 1.0 / hz, |_, _| 5.0 * MS), [], "{hz} Hz");
        }
    }

    /// A display that is slower than the page thought, as when a phone starts to save power: it is
    /// tried once whether a lower level helps, and as it doesn't, the picture is High again for
    /// good. The same holds for a machine that is slow at something other than drawing.
    #[test]
    fn what_no_level_helps_with_keeps_the_picture() {
        for (display, cost) in [(1.0 / 30.0, 5.0), (1.0 / 60.0, 70.0), (1.0 / 1000.0, 41.0)] {
            let mut auto = Auto::new(Some(1.0 / 60.0));
            let changes = play(&mut auto, 1800.0, display, |_, _| cost * MS);
            let levels: Vec<Level> = changes.iter().map(|c| c.1).collect();
            assert_eq!(levels, [Level::Medium, Level::Low, Level::High]);
            assert!(changes[2].0 < 25.0, "{changes:?}");
        }
    }

    /// The same with other programs taking more and less of the machine: it doesn't try over and over.
    #[test]
    fn an_uneven_load_doesnt_have_it_try_over_and_over() {
        let mut auto = Auto::new(Some(1.0 / 60.0));
        let load = |t: f32| 1.0 + 0.5 * ((t / 7.0).floor() * 12.9898).sin();
        let changes = play(&mut auto, 1800.0, 1.0 / 60.0, |_, t| 120.0 * MS * load(t));
        assert!(changes.iter().filter(|c| c.0 < 60.0).count() <= 3, "{changes:?}");
        assert!(changes.len() <= 12, "{changes:?}");
    }

    /// A machine too slow for High goes to the first level that is quick enough within seconds,
    /// and later tries for more ever more seldom. One too slow for Low stays there.
    #[test]
    fn a_slow_machine_settles() {
        for (costs, settles) in [
            ([30.0, 14.0, 9.0], Level::Medium),
            ([40.0, 30.0, 14.0], Level::Low),
            ([90.0, 70.0, 40.0], Level::Low),
            ([600.0, 400.0, 250.0], Level::Low),
        ] {
            let mut auto = Auto::new(Some(1.0 / 60.0));
            let changes = play(&mut auto, 1800.0, 1.0 / 60.0, |l, _| costs[l as usize] * MS);
            let there = changes.iter().find(|c| c.1 == settles).expect("gets there");
            assert!(there.0 < 30.0, "{costs:?}: {changes:?}");
            assert_eq!(auto.level, settles);
            // Up and down again are two changes; half an hour has room for three such tries.
            assert!(changes.len() <= 2 + 3 * 2, "{costs:?}: {changes:?}");
            if costs[2] > 22.0 {
                assert_eq!(changes.len(), 2, "{costs:?}: {changes:?}");
            }
        }
    }

    /// A pace a little uneven, right at the limit, doesn't have it hop between two levels.
    #[test]
    fn it_doesnt_hop_at_the_limit() {
        let mut auto = Auto::new(Some(1.0 / 144.0));
        let changes = play(&mut auto, 1800.0, 1.0 / 144.0, |l, t| {
            [23.0, 21.0, 12.0][l as usize] * MS * (1.0 + 0.15 * (t * 1.7).sin())
        });
        assert!(changes.len() <= 9, "{changes:?}");
    }

    /// A long battle lowers it; once that is over the picture comes back, step by step.
    #[test]
    fn it_comes_back_after_a_battle() {
        let mut auto = Auto::new(Some(1.0 / 60.0));
        let battle = |l: Level, t: f32| [40.0, 25.0, 15.0][l as usize] * MS * if t < 60.0 { 1.0 } else { 0.3 };
        let changes = play(&mut auto, 60.0, 1.0 / 60.0, battle);
        assert_eq!(changes.iter().map(|c| c.1).collect::<Vec<_>>()[..2], [Level::Medium, Level::Low]);
        play(&mut auto, 400.0, 1.0 / 60.0, |l, _| battle(l, 100.0));
        assert_eq!(auto.level, Level::High);
    }

    /// Hitches, a spell in the background and the first seconds of a match don't count.
    #[test]
    fn breaks_and_beginnings_dont_count() {
        let mut auto = Auto::new(None);
        for k in 0..40_000 {
            // A second's hitch every ten, half a minute hidden now and then.
            let dt = if k % 600 == 0 { 1.0 } else { 1.0 / 60.0 };
            auto.frame(if k % 7000 == 0 { 30.0 } else { dt });
        }
        assert_eq!((auto.level, auto.patience), (Level::High, PATIENCE.0));
        for _ in 0..20 {
            auto.pause(SETTLE.0);
            (0..14).for_each(|_| auto.frame(0.35));
        }
        assert_eq!(auto.level, Level::High);
    }

    /// At Low the battlefield's camera draws into a picture that counts as many logical pixels as
    /// the window, and another draws the HUD on the window; at High all is as it was.
    #[test]
    fn the_battlefield_is_drawn_smaller_under_a_sharp_hud() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>().init_resource::<Level>().add_systems(Update, fit_screen);
        let resolution = bevy::window::WindowResolution::new(1688, 780).with_scale_factor_override(2.0);
        app.world_mut().spawn((Window { resolution, ..default() }, bevy::window::PrimaryWindow));
        let camera = app.world_mut().spawn((Battlefield, Camera3d::default())).id();
        let glasses = |app: &mut App| app.world_mut().query::<&Camera2d>().iter(app.world()).count();
        app.update();
        assert_eq!(glasses(&mut app), 0);
        for (level, size) in [(Level::Low, (844, 390)), (Level::Medium, (1266, 585)), (Level::Low, (844, 390))] {
            app.insert_resource(level);
            app.update();
            let Some(RenderTarget::Image(picture)) = app.world().get::<RenderTarget>(camera) else {
                panic!("draws into a picture")
            };
            let image = app.world().resource::<Assets<Image>>().get(&picture.handle).unwrap();
            assert_eq!((image.width(), image.height()), size);
            assert_eq!(image.height() as f32 / picture.scale_factor, 390.0);
            assert_eq!(glasses(&mut app), 1);
        }
        app.insert_resource(Level::High);
        app.update();
        assert!(matches!(app.world().get::<RenderTarget>(camera), Some(RenderTarget::Window(_))));
        assert_eq!((glasses(&mut app), app.world_mut().query::<&ImageNode>().iter(app.world()).count()), (0, 0));
    }

    /// The battlefield's picture on a phone, a laptop, a desk's screen and a 4K one.
    #[test]
    fn the_battlefield_shrinks_no_further_than_looks_fine() {
        let at = |level: Level, w, h, scale| level.screen(UVec2::new(w, h), scale).y;
        for (w, h, scale) in [(1688, 780, 2.0), (1920, 1080, 1.0), (3840, 2160, 1.0)] {
            assert_eq!(at(Level::High, w, h, scale), h);
        }
        assert_eq!([at(Level::Medium, 1688, 780, 2.0), at(Level::Low, 1688, 780, 2.0)], [585, 390]);
        assert_eq!([at(Level::Medium, 1366, 768, 1.0), at(Level::Low, 1366, 768, 1.0)], [768, 720]);
        assert_eq!([at(Level::Medium, 1920, 1080, 1.0), at(Level::Low, 1920, 1080, 1.0)], [1080, 720]);
        assert_eq!([at(Level::Medium, 3840, 2160, 1.0), at(Level::Low, 3840, 2160, 1.0)], [1620, 1080]);
        // `?density=1` on a phone draws one to a logical pixel already.
        assert_eq!(at(Level::Low, 844, 390, 1.0), 390);
    }
}
