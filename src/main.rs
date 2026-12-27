mod ai;
mod audio;
mod fx;
mod game;
mod game_input;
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
mod theme;
mod types;
mod ui;
mod vector_font;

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
use crate::render::{build_debug_overlay, build_scene_batch, collect_lights};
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
            start_time: now,
            last_frame: now,
            fps_accum: 0.0,
            fps_frames: 0,
            fps: 60,
        }
    }

    fn toggle_fullscreen(&self) {
        let Some(win) = &self.window else {
            return;
        };
        if win.fullscreen().is_some() {
            win.set_fullscreen(None);
        } else {
            win.set_fullscreen(Some(Fullscreen::Borderless(None)));
        }
    }

    fn update_and_render(&mut self) {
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

        // Опрос геймпада + обработка ввода + симуляция
        self.input.poll_gamepad();
        if self.input.fullscreen_toggled() {
            self.toggle_fullscreen();
        }
        self.game
            .handle_input(&self.input, &mut self.audio, screen_w, screen_h);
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

        let mut beat_pal = self.game.theme.active;
        if beat > 0.01 {
            beat_pal.ambient_light =
                lerp_color(beat_pal.ambient_light, beat_pal.frame_portal_b, beat * 0.24);
        }
        let lights = collect_lights(&self.game, &beat_pal, p_alpha, r_alpha, time, beat);

        let debug_blit = build_debug_overlay(
            &self.game,
            &layout,
            self.fps,
            renderer.is_bloom_active(),
            renderer.debug_mip_sizes(),
            &mut self.debug_shapes,
        );

        let frame_params = FrameParams {
            layout: &layout,
            theme_id: self.game.theme.id,
            pal: &beat_pal,
            lights: &lights,
            lighting_enabled: self.game.lighting_enabled,
            postfx_mode: self.game.postfx_mode,
            bloom_intensity: self.game.save.settings.bloom_intensity,
            time,
            beat,
            combo_heat: self.game.theme.combo_heat,
            slowmo: self.game.slowmo_factor(),
            shake: self.game.fx.shake,
            dpi_scale: scale as f32,
            world_split,
            debug_blit,
        };

        renderer.render_frame(&frame_params, &self.hdr_shapes, &self.debug_shapes);
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let attrs = Window::default_attributes()
            .with_title("Neon Snake")
            .with_inner_size(LogicalSize::new(800.0, 880.0))
            .with_min_inner_size(LogicalSize::new(420.0, 480.0));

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
            WindowEvent::Resized(new_size) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.on_resize(new_size.width, new_size.height);
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                if let (Some(win), Some(renderer)) = (&self.window, &mut self.renderer) {
                    let s = win.inner_size();
                    renderer.on_resize(s.width, s.height);
                }
            }
            WindowEvent::RedrawRequested => {
                self.update_and_render();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(win) = &self.window {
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
