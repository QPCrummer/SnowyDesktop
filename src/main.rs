#![windows_subsystem = "windows"] // Turn off console.

use egui::{Color32, ColorImage, Context, LayerId, Mesh, Order, Pos2, Rect, TextureHandle, TextureId, TextureOptions, Vec2};
use egui_overlay::egui_window_glfw_passthrough::glfw::PixelImage;
use egui_overlay::EguiOverlay;
use image::imageops::FilterType;
use image::{imageops, ImageReader};
use rand::random_range;
use std::collections::BTreeMap;
use std::f32::consts::PI;
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

pub const SNOWFLAKE_PNGS: [&[u8]; 19] = [
    include_bytes!("../assets/snowflakes/snowflake1.png"),
    include_bytes!("../assets/snowflakes/snowflake2.png"),
    include_bytes!("../assets/snowflakes/snowflake3.png"),
    include_bytes!("../assets/snowflakes/snowflake4.png"),
    include_bytes!("../assets/snowflakes/snowflake5.png"),
    include_bytes!("../assets/snowflakes/snowflake6.png"),
    include_bytes!("../assets/snowflakes/snowflake7.png"),
    include_bytes!("../assets/snowflakes/snowflake8.png"),
    include_bytes!("../assets/snowflakes/snowflake9.png"),
    include_bytes!("../assets/snowflakes/snowflake10.png"),
    include_bytes!("../assets/snowflakes/snowflake11.png"),
    include_bytes!("../assets/snowflakes/snowflake12.png"),
    include_bytes!("../assets/snowflakes/snowflake13.png"),
    include_bytes!("../assets/snowflakes/snowflake14.png"),
    include_bytes!("../assets/snowflakes/snowflake15.png"),
    include_bytes!("../assets/snowflakes/snowflake16.png"),
    include_bytes!("../assets/snowflakes/snowflake17.png"),
    include_bytes!("../assets/snowflakes/snowflake18.png"),
    include_bytes!("../assets/snowflakes/snowflake19.png"),
];
const ICON: &[u8] = include_bytes!("../assets/icon.png");

static SNOWFLAKE_TEXTURES: OnceLock<Vec<TextureHandle>> = OnceLock::new();

fn decode_png_rgba(bytes: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
    let reader = ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let rgba = reader.decode().map_err(|e| e.to_string())?.to_rgba8();
    Ok((rgba.width() as usize, rgba.height() as usize, rgba.into_raw()))
}

pub fn snowflake_textures(ctx: &Context) -> &[TextureHandle] {
    SNOWFLAKE_TEXTURES.get_or_init(|| {
        SNOWFLAKE_PNGS
            .iter()
            .enumerate()
            .map(|(i, bytes)| {
                let (w, h, rgba) = decode_png_rgba(bytes)
                    .unwrap_or_else(|e| panic!("failed to decode snowflake_{i}.png: {e}"));
                let color_image = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                ctx.load_texture(format!("snowflake_{i}"), color_image, TextureOptions::LINEAR)
            })
            .collect()
    })
}

#[inline]
pub fn snowflake_texture_id(ctx: &Context, index: usize) -> TextureId {
    let textures = snowflake_textures(ctx);
    textures[index % textures.len()].id()
}

const TARGET_FPS: f64 = 60.0;
const FRAME_INTERVAL: Duration = Duration::from_nanos((1_000_000_000.0 / TARGET_FPS) as u64);
const BASE_WIDTH: f64 = 2560.0;
const BASE_HEIGHT: f64 = 1600.0;
const BASE_AREA: f64 = BASE_WIDTH * BASE_HEIGHT;
const BASE_MAX_FLAKES: usize = 80;
const MIN_FLAKES: usize = 16;
const MAX_FLAKES_CAP: usize = 240;
static FLAKES_CAP: OnceLock<usize> = OnceLock::new();
const SPAWN_PER_SEC: f32 = 4.0;
const UV_CORNERS: [Pos2; 4] = [
    Pos2::new(0.0, 0.0),
    Pos2::new(1.0, 0.0),
    Pos2::new(1.0, 1.0),
    Pos2::new(0.0, 1.0),
];

fn main() {
    egui_overlay::start(BlizzardMaker {
        first_launch: true,
        flakes: Vec::new(),
        last_tick: None,
        spawn_accum: 0.0,
        batches: BTreeMap::new()
    });
}

pub struct BlizzardMaker {
    pub first_launch: bool,
    pub flakes: Vec<Snowflake>,
    pub last_tick: Option<Instant>,
    pub spawn_accum: f32,
    batches: BTreeMap<TextureId, Mesh>, // Mesh buffer
}

pub struct Snowflake {
    pos: Pos2,
    size: f32,
    angle: f32, // rads
    speed_y: f32,  // px/s
    spin_speed: f32, // rad/s
    id: TextureId, // Cached id
}

pub fn max_flakes_for_rect(rect: Rect, pixels_per_point: f32) -> usize {
    let ppp = f64::from(pixels_per_point.max(0.5));
    let width_px = f64::from(rect.width().max(0.0)) * ppp;
    let height_px = f64::from(rect.height().max(0.0)) * ppp;
    let area = width_px * height_px;

    if area <= 0.0 {
        return MIN_FLAKES;
    }

    let scaled = (BASE_MAX_FLAKES as f64) * (area / BASE_AREA);
    (scaled.round() as usize).clamp(MIN_FLAKES, MAX_FLAKES_CAP)
}

pub fn max_flakes_for_context(ctx: &Context) -> usize {
    *FLAKES_CAP.get_or_init(|| {
        let (rect, ppp) = ctx.input(|i| (i.screen_rect(), i.pixels_per_point()));
        max_flakes_for_rect(rect, ppp)
    })
}

#[inline]
fn append_rotated_quad(
    mesh: &mut Mesh,
    center: Pos2,
    size: f32,
    angle_rad: f32,
    tint: Color32,
) {
    let base_vertex = mesh.vertices.len() as u32;
    let half = size * 0.5;
    let (sin, cos) = angle_rad.sin_cos();

    let corners = [
        Vec2::new(-half, -half),
        Vec2::new(half, -half),
        Vec2::new(half, half),
        Vec2::new(-half, half),
    ];

    for (corner, uv) in corners.into_iter().zip(UV_CORNERS) {
        let rotated = Vec2::new(
            corner.x * cos - corner.y * sin,
            corner.x * sin + corner.y * cos,
        );
        mesh.vertices.push(egui::epaint::Vertex {
            pos: center + rotated,
            uv,
            color: tint,
        });
    }

    mesh.indices.extend_from_slice(&[
        base_vertex,
        base_vertex + 1,
        base_vertex + 2,
        base_vertex,
        base_vertex + 2,
        base_vertex + 3,
    ]);
}

fn update_and_draw_snowflakes(egui_context: &Context, blizzard: &mut BlizzardMaker, dt: f32) {
    let screen_rect = egui_context.screen_rect();
    let painter = egui_context.layer_painter(LayerId::new(Order::Foreground, "snow_layer".into()));

    // Clear and reuse existing Meshes
    for mesh in blizzard.batches.values_mut() {
        mesh.vertices.clear();
        mesh.indices.clear();
    }

    blizzard.flakes.retain_mut(|flake| {
        flake.pos.y += flake.speed_y * dt;
        flake.angle += flake.spin_speed * dt;

        if flake.pos.y - flake.size * 0.5 > screen_rect.max.y {
            return false;
        }

        // Allocate necessary space
        let mesh = blizzard.batches.entry(flake.id).or_insert_with(|| {
            let mut m = Mesh::with_texture(flake.id);
            m.reserve_vertices(128);
            m.reserve_triangles(64);
            m
        });

        append_rotated_quad(mesh, flake.pos, flake.size, flake.angle, Color32::WHITE);
        true
    });

    for mesh in blizzard.batches.values() {
        if !mesh.indices.is_empty() {
            painter.add(mesh.clone());
        }
    }
}

fn generate_snowflakes(egui_context: &Context, blizzard: &mut BlizzardMaker, dt: f32) {
    blizzard.spawn_accum += SPAWN_PER_SEC * dt;
    let screen_rect = egui_context.screen_rect();

    while blizzard.spawn_accum >= 1.0 && blizzard.flakes.len() < max_flakes_for_rect(screen_rect, egui_context.pixels_per_point()) {
        blizzard.spawn_accum -= 1.0;

        let size = random_range(18.0..=64.0);
        let half = size * 0.5;
        let x = random_range((screen_rect.min.x - half)..=(screen_rect.max.x + half));
        let y = screen_rect.min.y - half;

        // Generate random flake
        blizzard.flakes.push(Snowflake {
            pos: Pos2::new(x, y),
            size,
            angle: random_range(0.0..(2.0 * PI)),
            speed_y: random_range(35.0..=110.0),
            spin_speed: random_range(-1.5..=1.5),
            id: snowflake_texture_id(egui_context, random_range(0..SNOWFLAKE_PNGS.len())),
        });
    }
}

impl EguiOverlay for BlizzardMaker {
    fn gui_run(
        &mut self,
        egui_context: &Context,
        _default_gfx_backend: &mut egui_overlay::egui_render_three_d::ThreeDBackend,
        glfw_backend: &mut egui_overlay::egui_window_glfw_passthrough::GlfwBackend,
    ) {
        // Initial setup
        if self.first_launch {
            self.first_launch = false;
            glfw_backend.window.set_decorated(false);
            glfw_backend.set_passthrough(true);
            glfw_backend.window.maximize();
            glfw_backend.window.set_title("Merry Christmas!");

            // Set icon image
            let reader = ImageReader::new(std::io::Cursor::new(ICON))
                .with_guessed_format()
                .unwrap();
            let rgba = reader.decode().map_err(|e| e.to_string()).unwrap().to_rgba8();
            let sizes = [16_u32, 32, 48];

            let pixels: Vec<PixelImage> = sizes
                .iter()
                .map(|&size| {
                    let resized = imageops::resize(&rgba, size, size, FilterType::Lanczos3);
                    let packed = resized
                        .pixels()
                        .map(|p| {
                            let [r, g, b, a] = p.0;
                            // GLFW PixelImage expects RGBA packed into u32, I hope
                            u32::from_le_bytes([r, g, b, a])
                        })
                        .collect();

                    PixelImage {
                        width: size,
                        height: size,
                        pixels: packed,
                    }
                })
                .collect();
            glfw_backend.window.set_icon_from_pixels(pixels);

            // Sprinkle a few flakes around so the first frame isn't empty
            self.spawn_accum = 8.0;
        }

        // Frame pacing code
        let now = Instant::now();
        let dt = self
            .last_tick
            .map(|prev| now.saturating_duration_since(prev).as_secs_f32().min(0.1))
            .unwrap_or(1.0 / 60.0); // Assume 60 FPS if an error happens
        self.last_tick = Some(now);

        generate_snowflakes(egui_context, self, dt);
        update_and_draw_snowflakes(egui_context, self, dt);

        let elapsed = now.elapsed();
        let sleep_for = FRAME_INTERVAL.saturating_sub(elapsed);
        egui_context.request_repaint_after(sleep_for);

        // Fallback pacing
        if sleep_for > Duration::from_millis(2) {
            thread::sleep(sleep_for - Duration::from_millis(1));
        }
    }
}