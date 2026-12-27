mod ai;
mod audio;
mod fx;
mod game;
mod grid;
mod lighting;
mod map;
mod postfx;
mod render;
mod storage;
mod theme;
mod types;

use macroquad::prelude::*;

use crate::audio::AudioBank;
use crate::game::Game;
use crate::lighting::Lighting2D;
use crate::postfx::PostFx;
use crate::render::draw_game;
use crate::storage::SaveData;

fn window_conf() -> Conf {
    Conf {
        window_title: "Neon Snake".to_owned(),
        window_width: 760,
        window_height: 840,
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
    let mut lighting = Lighting2D::new(&game.map, game.map_version);

    loop {
        game.handle_input(&mut audio);
        game.update(get_frame_time(), &audio);
        lighting.sync_map(&game.map, game.map_version);

        postfx.begin_scene(game.postfx_mode, game.theme.dynamic_bg());
        draw_game(&game, &audio, &lighting);
        postfx.end_and_present(
            game.postfx_mode,
            get_time() as f32,
            game.fx.shake,
            game.slowmo_factor(),
        );

        next_frame().await;
    }
}
