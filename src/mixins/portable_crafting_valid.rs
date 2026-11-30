fn hook(game: &Game<'_>, guest: &Guest, pos: [i32; 3]) -> core::ops::ControlFlow<bool> {
    use core::ops::ControlFlow::{Break, Continue};
    if pos[1] != game.world.bottom_y() - 1 {
        return Continue(());
    }
    let carried = guest.inventory.iter().chain([&guest.offhand]).flatten();
    Break(carried.into_iter().any(|stack| stack.item.as_ref() == "minecraft:crafting_table"))
}
