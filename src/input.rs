use std::collections::HashSet;

use glam::{Vec2, vec2};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::{KeyCode, PhysicalKey};

use crate::types::Direction;

#[derive(Clone, Debug, Default)]
pub struct GamepadFrame {
    pub p1_dir: Option<Direction>,
    pub p1_boost: bool,
    pub confirm: bool,
    pub back: bool,
    pub pause: bool,
    pub restart: bool,
    pub connected: bool,
}

pub struct InputState {
    keys_down: HashSet<KeyCode>,
    keys_pressed: HashSet<KeyCode>,
    pub mouse_pos: Vec2,
    pub mouse_moved: bool,
    pub mouse_left_down: bool,
    pub mouse_left_pressed: bool,
    pub scroll_lines: f32,
    pub window_focused: bool,
    pub focus_lost: bool,
    pub any_gesture: bool,
    pub gamepad: GamepadFrame,
    #[cfg(not(target_arch = "wasm32"))]
    gilrs: Option<gilrs::Gilrs>,
    #[cfg(not(target_arch = "wasm32"))]
    stick_x: f32,
    #[cfg(not(target_arch = "wasm32"))]
    stick_y: f32,
    #[cfg(not(target_arch = "wasm32"))]
    last_stick_dir: Option<Direction>,
    #[cfg(not(target_arch = "wasm32"))]
    boost_triggers: u8,
}

impl Default for InputState {
    fn default() -> Self {
        Self::new()
    }
}

impl InputState {
    pub fn new() -> Self {
        Self {
            keys_down: HashSet::with_capacity(32),
            keys_pressed: HashSet::with_capacity(16),
            mouse_pos: Vec2::ZERO,
            mouse_moved: false,
            mouse_left_down: false,
            mouse_left_pressed: false,
            scroll_lines: 0.0,
            window_focused: true,
            focus_lost: false,
            any_gesture: false,
            gamepad: GamepadFrame::default(),
            #[cfg(not(target_arch = "wasm32"))]
            gilrs: gilrs::Gilrs::new().ok(),
            #[cfg(not(target_arch = "wasm32"))]
            stick_x: 0.0,
            #[cfg(not(target_arch = "wasm32"))]
            stick_y: 0.0,
            #[cfg(not(target_arch = "wasm32"))]
            last_stick_dir: None,
            #[cfg(not(target_arch = "wasm32"))]
            boost_triggers: 0,
        }
    }

    pub fn on_window_event(&mut self, event: &WindowEvent, scale_factor: f64) {
        let scale = scale_factor.max(0.5) as f32;
        match event {
            WindowEvent::KeyboardInput { event: key_ev, .. } => {
                if let PhysicalKey::Code(code) = key_ev.physical_key {
                    match key_ev.state {
                        ElementState::Pressed => {
                            self.any_gesture = true;
                            if !key_ev.repeat && !self.keys_down.contains(&code) {
                                self.keys_pressed.insert(code);
                            }
                            self.keys_down.insert(code);
                        }
                        ElementState::Released => {
                            self.keys_down.remove(&code);
                        }
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let next = vec2(position.x as f32 / scale, position.y as f32 / scale);
                if (next - self.mouse_pos).length_squared() > 1.0 {
                    self.mouse_moved = true;
                }
                self.mouse_pos = next;
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => {
                    self.any_gesture = true;
                    if !self.mouse_left_down {
                        self.mouse_left_pressed = true;
                    }
                    self.mouse_left_down = true;
                }
                ElementState::Released => {
                    self.mouse_left_down = false;
                }
            },
            WindowEvent::MouseWheel { delta, .. } => match delta {
                MouseScrollDelta::LineDelta(_, y) => self.scroll_lines += *y,
                MouseScrollDelta::PixelDelta(pos) => self.scroll_lines += pos.y as f32 / 32.0,
            },
            WindowEvent::Focused(focused) => {
                if !*focused && self.window_focused {
                    self.focus_lost = true;
                    self.keys_down.clear();
                    self.mouse_left_down = false;
                }
                self.window_focused = *focused;
            }
            _ => {}
        }
    }

    pub fn is_key_down(&self, code: KeyCode) -> bool {
        self.keys_down.contains(&code)
    }

    pub fn is_key_pressed(&self, code: KeyCode) -> bool {
        self.keys_pressed.contains(&code)
    }

    pub fn is_alt_down(&self) -> bool {
        self.is_key_down(KeyCode::AltLeft) || self.is_key_down(KeyCode::AltRight)
    }

    pub fn fullscreen_toggled(&self) -> bool {
        self.is_key_pressed(KeyCode::F11)
            || (self.is_alt_down() && self.is_key_pressed(KeyCode::Enter))
    }

    pub fn nav_up(&self) -> bool {
        self.is_key_pressed(KeyCode::ArrowUp)
            || self.is_key_pressed(KeyCode::KeyW)
            || self.gamepad.p1_dir == Some(Direction::Up)
    }

    pub fn nav_down(&self) -> bool {
        self.is_key_pressed(KeyCode::ArrowDown)
            || self.is_key_pressed(KeyCode::KeyS)
            || self.gamepad.p1_dir == Some(Direction::Down)
    }

    pub fn nav_left(&self) -> bool {
        self.is_key_pressed(KeyCode::ArrowLeft)
            || self.is_key_pressed(KeyCode::KeyA)
            || self.gamepad.p1_dir == Some(Direction::Left)
    }

    pub fn nav_right(&self) -> bool {
        self.is_key_pressed(KeyCode::ArrowRight)
            || self.is_key_pressed(KeyCode::KeyD)
            || self.gamepad.p1_dir == Some(Direction::Right)
    }

    pub fn nav_confirm(&self) -> bool {
        (self.is_key_pressed(KeyCode::Enter) && !self.is_alt_down())
            || self.is_key_pressed(KeyCode::Space)
            || self.gamepad.confirm
    }

    pub fn nav_back(&self) -> bool {
        self.is_key_pressed(KeyCode::Escape)
            || self.is_key_pressed(KeyCode::Backspace)
            || self.gamepad.back
    }

    pub fn end_frame(&mut self) {
        self.keys_pressed.clear();
        self.mouse_moved = false;
        self.mouse_left_pressed = false;
        self.scroll_lines = 0.0;
        self.focus_lost = false;
        self.any_gesture = false;
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn trigger_bit(btn: gilrs::Button) -> Option<u8> {
        match btn {
            gilrs::Button::LeftTrigger => Some(1 << 0),
            gilrs::Button::LeftTrigger2 => Some(1 << 1),
            gilrs::Button::RightTrigger => Some(1 << 2),
            gilrs::Button::RightTrigger2 => Some(1 << 3),
            _ => None,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn clear_gamepad_held(&mut self) {
        self.stick_x = 0.0;
        self.stick_y = 0.0;
        self.last_stick_dir = None;
        self.boost_triggers = 0;
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn poll_gamepad(&mut self) {
        let mut frame = GamepadFrame::default();
        let Some(gilrs) = &mut self.gilrs else {
            self.gamepad = frame;
            return;
        };

        let mut disconnected_any = false;
        while let Some(gilrs::Event { event, .. }) = gilrs.next_event() {
            match event {
                gilrs::EventType::ButtonPressed(btn, _) => {
                    self.any_gesture = true;
                    if let Some(bit) = Self::trigger_bit(btn) {
                        self.boost_triggers |= bit;
                    } else {
                        match btn {
                            gilrs::Button::DPadUp => frame.p1_dir = Some(Direction::Up),
                            gilrs::Button::DPadDown => frame.p1_dir = Some(Direction::Down),
                            gilrs::Button::DPadLeft => frame.p1_dir = Some(Direction::Left),
                            gilrs::Button::DPadRight => frame.p1_dir = Some(Direction::Right),
                            gilrs::Button::South => frame.confirm = true,
                            gilrs::Button::East => frame.back = true,
                            gilrs::Button::Start => frame.pause = true,
                            gilrs::Button::West => frame.restart = true,
                            _ => {}
                        }
                    }
                }
                gilrs::EventType::ButtonReleased(btn, _) => {
                    if let Some(bit) = Self::trigger_bit(btn) {
                        self.boost_triggers &= !bit;
                    }
                }
                gilrs::EventType::AxisChanged(axis, val, _) => match axis {
                    gilrs::Axis::LeftStickX => self.stick_x = val,
                    gilrs::Axis::LeftStickY => self.stick_y = val,
                    _ => {}
                },
                gilrs::EventType::Disconnected => {
                    disconnected_any = true;
                }
                _ => {}
            }
        }

        frame.connected = gilrs.gamepads().any(|(_, gp)| gp.is_connected());
        if disconnected_any || !frame.connected {
            self.clear_gamepad_held();
        }

        let deadzone = 0.52;
        let stick_dir = if self.stick_x.abs() > deadzone || self.stick_y.abs() > deadzone {
            if self.stick_x.abs() > self.stick_y.abs() {
                if self.stick_x > 0.0 {
                    Some(Direction::Right)
                } else {
                    Some(Direction::Left)
                }
            } else if self.stick_y > 0.0 {
                Some(Direction::Up)
            } else {
                Some(Direction::Down)
            }
        } else {
            None
        };

        if stick_dir != self.last_stick_dir {
            if frame.p1_dir.is_none() {
                frame.p1_dir = stick_dir;
            }
            self.last_stick_dir = stick_dir;
        }

        frame.p1_boost = self.boost_triggers != 0;
        self.gamepad = frame;
    }

    #[cfg(target_arch = "wasm32")]
    pub fn poll_gamepad(&mut self) {
        self.gamepad = GamepadFrame::default();
    }
}
