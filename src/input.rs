use macroquad::prelude::*;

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

#[cfg(not(target_arch = "wasm32"))]
pub struct InputManager {
    gilrs: Option<gilrs::Gilrs>,
    stick_x: f32,
    stick_y: f32,
    last_stick_dir: Option<Direction>,
    /// Битовая маска удерживаемых триггеров (LT/LT2/RT/RT2), чтобы отпускание одного не сбрасывало буст.
    boost_triggers: u8,
}

#[cfg(not(target_arch = "wasm32"))]
impl Default for InputManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl InputManager {
    pub fn new() -> Self {
        Self {
            gilrs: gilrs::Gilrs::new().ok(),
            stick_x: 0.0,
            stick_y: 0.0,
            last_stick_dir: None,
            boost_triggers: 0,
        }
    }

    fn trigger_bit(btn: gilrs::Button) -> Option<u8> {
        match btn {
            gilrs::Button::LeftTrigger => Some(1 << 0),
            gilrs::Button::LeftTrigger2 => Some(1 << 1),
            gilrs::Button::RightTrigger => Some(1 << 2),
            gilrs::Button::RightTrigger2 => Some(1 << 3),
            _ => None,
        }
    }

    fn clear_held_state(&mut self) {
        self.stick_x = 0.0;
        self.stick_y = 0.0;
        self.last_stick_dir = None;
        self.boost_triggers = 0;
    }

    pub fn poll_gamepad(&mut self) -> GamepadFrame {
        let mut frame = GamepadFrame::default();
        let Some(gilrs) = &mut self.gilrs else {
            return frame;
        };

        let mut disconnected_any = false;
        while let Some(gilrs::Event { event, .. }) = gilrs.next_event() {
            match event {
                gilrs::EventType::ButtonPressed(btn, _) => {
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
            self.clear_held_state();
        }

        // Обработка левого стика с мёртвой зоной 0.52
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
        frame
    }
}

#[cfg(target_arch = "wasm32")]
#[derive(Default)]
pub struct InputManager;

#[cfg(target_arch = "wasm32")]
impl InputManager {
    pub fn new() -> Self {
        Self
    }

    pub fn poll_gamepad(&mut self) -> GamepadFrame {
        GamepadFrame::default()
    }
}

pub fn mouse_pos_vec2() -> Vec2 {
    let (mx, my) = mouse_position();
    vec2(mx, my)
}
