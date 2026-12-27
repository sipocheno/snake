mod ai;
mod audio;
mod fx;
mod game;
mod postfx;
mod render;
mod storage;
mod types;

use macroquad::prelude::*;

use crate::audio::AudioBank;
use crate::game::Game;
use crate::postfx::PostFx;
use crate::render::{BG_COLOR, draw_game};
use crate::storage::SaveData;

fn window_conf() -> Conf {
    Conf {
        window_title: "Neon Snake".to_owned(),
        window_width: 740,
        window_height: 820,
        high_dpi: true,
        sample_count: 4,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    rand::srand(miniquad::date::now().to_bits());

    let save = SaveData::load();
    let mut audio = AudioBank::init(save.muted).await;
    let mut game = Game::from_save(&save);
    let mut postfx = PostFx::new();

    loop {
        game.handle_input(&mut audio);
        game.update(get_frame_time(), &audio);

        postfx.begin_scene(game.postfx_mode, BG_COLOR);
        draw_game(&game, &audio);
        postfx.end_and_present(game.postfx_mode, get_time() as f32, game.fx.shake);

        next_frame().await;
    }
}
