//! DAM's program: the window (or `--headless`), the launch options (`--record`, `--replay`, `--remote`...), the game.
fn main() -> bevy::app::AppExit {
    dam::arcade().run(dam::game)
}
