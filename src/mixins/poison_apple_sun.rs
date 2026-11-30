fn hook(game: &mut Game<'_>) {
    for mob in &mut game.mobs {
        if mob.species() == sunrise_client::mobs::Species::ZombieVillager
            && mob.extra.effects.iter().any(|effect| effect.id == "minecraft:fire_resistance" && effect.amplifier == 98)
        {
            mob.mod_fire_immune = true;
            mob.fire_ticks = 0;
        }
    }
}
