fn quest_pause(game: &Game<'_>) -> core::ops::ControlFlow<bool> {
    use core::ops::ControlFlow::{Break, Continue};
    if !matches!(game.mod_screen(), Some("strangely_charming_quest" | "strangely_charming_tutorial")) {
        return Continue(());
    }
    Break(game.has_singleplayer_server() && !game.is_published() && game.title.is_none())
}
