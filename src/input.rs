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
    boost_held: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl InputManager {
    pub fn new() -> Self {
        Self {
            gilrs: gilrs::Gilrs::new().ok(),
            stick_x: 0.0,
            stick_y: 0.0,
            last_stick_dir: None,
            boost_held: false,
        }
    }

    pub fn poll_gamepad(&mut self) -> GamepadFrame {
        let mut frame = GamepadFrame::default();
        let Some(gilrs) = &mut self.gilrs else {
            return frame;
        };

        frame.connected = gilrs.gamepads().next().is_some();

        while let Some(gilrs::Event { event, .. }) = gilrs.next_event() {
            match event {
                gilrs::EventType::ButtonPressed(btn, _) => match btn {
                    gilrs::Button::DPadUp => frame.p1_dir = Some(Direction::Up),
                    gilrs::Button::DPadDown => frame.p1_dir = Some(Direction::Down),
                    gilrs::Button::DPadLeft => frame.p1_dir = Some(Direction::Left),
                    gilrs::Button::DPadRight => frame.p1_dir = Some(Direction::Right),
                    gilrs::Button::South => frame.confirm = true,
                    gilrs::Button::East => frame.back = true,
                    gilrs::Button::Start => frame.pause = true,
                    gilrs::Button::West => frame.restart = true,
                    gilrs::Button::RightTrigger
                    | gilrs::Button::RightTrigger2
                    | gilrs::Button::LeftTrigger
                    | gilrs::Button::LeftTrigger2 => {
                        self.boost_held = true;
                    }
                    _ => {}
                },
                gilrs::EventType::ButtonReleased(btn, _) => match btn {
                    gilrs::Button::RightTrigger
                    | gilrs::Button::RightTrigger2
                    | gilrs::Button::LeftTrigger
                    | gilrs::Button::LeftTrigger2 => {
                        self.boost_held = false;
                    }
                    _ => {}
                },
                gilrs::EventType::AxisChanged(axis, val, _) => match axis {
                    gilrs::Axis::LeftStickX => self.stick_x = val,
                    gilrs::Axis::LeftStickY => self.stick_y = val,
                    _ => {}
                },
                _ => {}
            }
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

        frame.p1_boost = self.boost_held;
        frame
    }
}

#[cfg(target_arch = "wasm32")]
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
