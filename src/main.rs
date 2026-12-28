mod achievements;
mod ai;
mod audio;
mod biomes;
mod challenges;
mod font;
mod fx;
mod game;
mod gfx;
mod grid;
mod i18n;
mod input;
mod map;
mod render;
mod replay;
mod rng;
mod roguelite;
mod storage;
mod types;
mod ui;

#[cfg(target_arch = "wasm32")]
use std::cell::RefCell;
#[cfg(target_arch = "wasm32")]
use std::rc::Rc;
use std::sync::Arc;

use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Fullscreen, Window, WindowId};

use crate::audio::AudioEngine;
use crate::game::Game;
use crate::gfx::{FrameParams, Renderer, ShapeBatch};
use crate::input::InputState;
use crate::render::{build_debug_overlay, build_scene_batch, collect_lights, collect_refracts};
use crate::storage::SaveData;
use crate::types::{BoardLayout, lerp_color};

struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    #[cfg(target_arch = "wasm32")]
    pending_renderer: Rc<RefCell<Option<Renderer>>>,

    audio: AudioEngine,
    input: InputState,
    game: Game,

    hdr_shapes: ShapeBatch,
    debug_shapes: ShapeBatch,

    occluded: bool,
    start_time: Instant,
    last_frame: Instant,
    fps_accum: f32,
    fps_frames: u32,
    fps: u32,
}

impl App {
    fn new() -> Self {
        let save = SaveData::load();
        let audio = AudioEngine::init(
            save.muted,
            save.music_enabled,
            save.settings.sfx_volume,
            save.settings.music_volume,
        );
        let game = Game::from_save(save);
        let now = Instant::now();

        Self {
            window: None,
            renderer: None,
            #[cfg(target_arch = "wasm32")]
            pending_renderer: Rc::new(RefCell::new(None)),
            audio,
            input: InputState::new(),
            game,
            hdr_shapes: ShapeBatch::new(),
            debug_shapes: ShapeBatch::new(),
            occluded: false,
            start_time: now,
            last_frame: now,
            fps_accum: 0.0,
            fps_frames: 0,
            fps: 60,
        }
    }

    fn toggle_fullscreen(&mut self) {
        let Some(win) = &self.window else {
            return;
        };
        let now_fs = if win.fullscreen().is_some() {
            win.set_fullscreen(None);
            false
        } else {
            win.set_fullscreen(Some(Fullscreen::Borderless(None)));
            true
        };
        self.game.save.settings.fullscreen = now_fs;
        self.game.persist_settings(&self.audio);
    }

    fn update_and_render(&mut self, event_loop: &ActiveEventLoop) {
        if self.occluded {
            return;
        }

        #[cfg(target_arch = "wasm32")]
        if self.renderer.is_none()
            && let Some(r) = self.pending_renderer.borrow_mut().take()
        {
            self.renderer = Some(r);
        }

        let Some(win) = self.window.as_ref().cloned() else {
            return;
        };
        let scale = win.scale_factor().max(0.5);
        let phys = win.inner_size();
        let screen_w = (phys.width as f64 / scale).max(1.0) as f32;
        let screen_h = (phys.height as f64 / scale).max(1.0) as f32;

        let now = Instant::now();
        let raw_dt = (now - self.last_frame).as_secs_f32().clamp(0.0, 0.1);
        self.last_frame = now;
        let time = (now - self.start_time).as_secs_f32();

        self.fps_accum += raw_dt;
        self.fps_frames = self.fps_frames.saturating_add(1);
        if self.fps_accum >= 0.45 {
            self.fps = (self.fps_frames as f32 / self.fps_accum).round() as u32;
            self.fps_accum = 0.0;
            self.fps_frames = 0;
        }

        self.input.poll_gamepad();
        if self.input.fullscreen_toggled() {
            self.toggle_fullscreen();
        }
        self.game
            .handle_input(&self.input, &mut self.audio, screen_w, screen_h);

        if self.game.quit_requested {
            self.game.persist_settings(&self.audio);
            event_loop.exit();
            return;
        }

        self.game.update(raw_dt, &mut self.audio);

        let mouse = self.input.mouse_pos;
        self.input.end_frame();

        let Some(renderer) = &mut self.renderer else {
            return;
        };

        renderer.sync_map(&self.game.map, self.game.map_version);

        let beat = self.audio.beat_pulse();
        let layout = BoardLayout::compute(screen_w, screen_h, self.game.shake_offset);

        self.hdr_shapes.clear();
        self.debug_shapes.clear();

        let (world_split, p_alpha, r_alpha) = build_scene_batch(
            &self.game,
            &self.audio,
            &layout,
            mouse,
            time,
            beat,
            &mut self.hdr_shapes,
        );

        let mut beat_pal = self.game.biome.active;
        if beat > 0.01 && !self.game.reduced_motion() {
            beat_pal.ambient_light =
                lerp_color(beat_pal.ambient_light, beat_pal.lantern_warm, beat * 0.20);
        }
        let lights = collect_lights(&self.game, &beat_pal, p_alpha, r_alpha, time, beat);
        let (refracts, refract_count) = collect_refracts(&self.game, &layout);

        let debug_blit = build_debug_overlay(
            &self.game,
            &layout,
            self.fps,
            renderer.hdr_format_name(),
            renderer.is_bloom_active(),
            renderer.debug_mip_sizes(),
            &mut self.debug_shapes,
        );

        let frame_params = FrameParams {
            layout: &layout,
            biome: self.game.biome.id,
            pal: &beat_pal,
            lights: &lights,
            lighting_enabled: self.game.save.settings.lighting_enabled,
            postfx_mode: self.game.save.settings.postfx_mode,
            bloom_intensity: self.game.save.settings.bloom_intensity,
            backdrop_brightness: self.game.save.settings.backdrop_brightness,
            reduced_motion: self.game.reduced_motion(),
            time,
            beat,
            combo_heat: self.game.biome.combo_heat,
            slowmo: self.game.slowmo_factor(),
            shake: self.game.fx.shake,
            refracts,
            refract_count,
            world_split,
            debug_blit,
        };

        renderer.render_frame(&frame_params, &self.hdr_shapes, &self.debug_shapes);
    }
}

/// Процедурная 64×64 иконка окна (нефритовая змейка + золотой лотос, без внешних файлов).
#[cfg(not(target_arch = "wasm32"))]
fn create_window_icon() -> Option<winit::window::Icon> {
    const SZ: u32 = 64;
    let mut rgba = vec![0u8; (SZ * SZ * 4) as usize];

    for y in 0..SZ {
        for x in 0..SZ {
            let nx = (x as f32 + 0.5) / SZ as f32 * 2.0 - 1.0;
            let ny = (y as f32 + 0.5) / SZ as f32 * 2.0 - 1.0;

            // Скруглённый тёмно-нефритовый медальон
            let qx = nx.abs() - 0.72;
            let qy = ny.abs() - 0.72;
            let box_d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - 0.22;

            let idx = ((y * SZ + x) * 4) as usize;
            if box_d > 0.02 {
                continue;
            }

            let alpha = ((0.02 - box_d) / 0.04).clamp(0.0, 1.0);
            let mut r = 16.0f32;
            let mut g = 30.0f32;
            let mut b = 26.0f32;

            // Золотая окантовка
            if box_d > -0.07 {
                r = 228.0;
                g = 186.0;
                b = 92.0;
            }

            // Изогнутое нефритовое тело змейки (S-кривая)
            let curve_x = (ny * 3.4).sin() * 0.36;
            let d_body = (nx - curve_x).abs();
            if ny.abs() < 0.62 && d_body < 0.20 {
                let cyl = (1.0 - (d_body / 0.20).powi(2)).max(0.0).sqrt();
                r = 46.0 + 48.0 * cyl;
                g = 156.0 + 78.0 * cyl;
                b = 112.0 + 52.0 * cyl;
            }

            // Алый лотос в правом верхнем углу
            let d_fruit = (nx - 0.42).hypot(ny + 0.42);
            if d_fruit < 0.19 {
                let s = (1.0 - d_fruit / 0.19).clamp(0.0, 1.0);
                r = 228.0 + 24.0 * s;
                g = 68.0 + 60.0 * s;
                b = 76.0 + 28.0 * s;
            }

            rgba[idx] = r.clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = g.clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = b.clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = (alpha * 255.0) as u8;
        }
    }

    winit::window::Icon::from_rgba(rgba, SZ, SZ).ok()
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let win_w = self.game.save.settings.window_width as f64;
        let win_h = self.game.save.settings.window_height as f64;

        let mut attrs = Window::default_attributes()
            .with_title("Serpent Sanctuary")
            .with_inner_size(LogicalSize::new(win_w, win_h))
            .with_min_inner_size(LogicalSize::new(480.0, 520.0));

        #[cfg(not(target_arch = "wasm32"))]
        {
            attrs = attrs.with_window_icon(create_window_icon());
            if self.game.save.settings.fullscreen {
                attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None)));
            }
        }

        let Ok(window) = event_loop.create_window(attrs) else {
            event_loop.exit();
            return;
        };

        #[cfg(target_arch = "wasm32")]
        {
            use winit::platform::web::WindowExtWebSys;
            if let Some(canvas) = window.canvas()
                && let Some(doc) = web_sys::window().and_then(|w| w.document())
                && let Some(root) = doc.document_element()
            {
                let _ = root.append_child(&canvas);
            }
        }

        let window = Arc::new(window);
        self.window = Some(Arc::clone(&window));

        #[cfg(not(target_arch = "wasm32"))]
        {
            match pollster::block_on(Renderer::new(
                Arc::clone(&window),
                &self.game.map,
                self.game.map_version,
            )) {
                Ok(r) => self.renderer = Some(r),
                Err(err) => {
                    eprintln!("Failed to initialize wgpu renderer: {err}");
                    event_loop.exit();
                    return;
                }
            }
        }

        #[cfg(target_arch = "wasm32")]
        {
            let slot = Rc::clone(&self.pending_renderer);
            let win_clone = Arc::clone(&window);
            let map_clone = crate::map::GameMap::generate(
                self.game.map_mode,
                self.game.wall_mode,
                self.game.game_mode,
                self.game.lasers_enabled,
                &mut crate::rng::DetRng::from_seed(self.game.rng.seed()),
            );
            let map_ver = self.game.map_version;
            wasm_bindgen_futures::spawn_local(async move {
                if let Ok(r) = Renderer::new(win_clone, &map_clone, map_ver).await {
                    *slot.borrow_mut() = Some(r);
                }
            });
        }

        window.request_redraw();
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let scale = self
            .window
            .as_ref()
            .map_or(1.0, |w| w.scale_factor().max(0.5));
        self.input.on_window_event(&event, scale);

        match event {
            WindowEvent::CloseRequested => {
                self.game.persist_settings(&self.audio);
                event_loop.exit();
            }
            WindowEvent::Occluded(occluded) => {
                self.occluded = occluded;
                if occluded {
                    event_loop.set_control_flow(ControlFlow::Wait);
                } else {
                    self.last_frame = Instant::now();
                    event_loop.set_control_flow(ControlFlow::Poll);
                    if let Some(win) = &self.window {
                        win.request_redraw();
                    }
                }
            }
            WindowEvent::Resized(new_size) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.on_resize(new_size.width, new_size.height);
                }
                if let Some(win) = &self.window
                    && win.fullscreen().is_none()
                    && new_size.width > 0
                    && new_size.height > 0
                {
                    let lw = (new_size.width as f64 / scale).round() as u32;
                    let lh = (new_size.height as f64 / scale).round() as u32;
                    self.game.save.settings.window_width = lw.clamp(520, 3840);
                    self.game.save.settings.window_height = lh.clamp(560, 2160);
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                if let (Some(win), Some(renderer)) = (&self.window, &mut self.renderer) {
                    let s = win.inner_size();
                    renderer.on_resize(s.width, s.height);
                }
            }
            WindowEvent::RedrawRequested => {
                self.update_and_render(event_loop);
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if !self.occluded
            && let Some(win) = &self.window
        {
            win.request_redraw();
        }
    }
}

fn main() {
    let Ok(event_loop) = EventLoop::new() else {
        eprintln!("Failed to create winit event loop");
        return;
    };
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::new();
    let _ = event_loop.run_app(&mut app);
}
