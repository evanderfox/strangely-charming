use mod_api::*;

pub fn harvest(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    click: &BlockClick<'_>,
) -> Option<()> {
    if click.hand != Hand::Main
        || player.may_build(host) != Some(true)
        || player.entity().is_crouching(host) == Some(true)
    {
        return None;
    }
    let pos = click.pos;
    let block = level.block(host, pos)?.id(host).owned_id();
    let state = level.block_state(host, pos)?;
    let (ripe_age, seed) = match block.as_str() {
        "minecraft:wheat" => ("7", "minecraft:wheat_seeds"),
        "minecraft:carrots" => ("7", "minecraft:carrot"),
        "minecraft:potatoes" => ("7", "minecraft:potato"),
        "minecraft:beetroots" => ("3", "minecraft:beetroot_seeds"),
        "minecraft:cocoa" => ("2", "minecraft:cocoa_beans"),
        "minecraft:nether_wart" => ("3", "minecraft:nether_wart"),
        _ => return None,
    };
    if state.property(&host.block_states(), "age").ok().flatten() != Some(ripe_age) {
        return None;
    }
    let state_name = if block == "minecraft:cocoa" {
        let metadata = host.block_states();
        let facing = state.property(&metadata, "facing").ok().flatten()?;
        format!("{block}[age=0,facing={facing}]")
    } else {
        format!("{block}[age=0]")
    };
    let replanted = host.block_state_id(&state_name)?;
    let mut drops = level
        .block_drops(host, pos, click.stack, Some(player.entity()))
        .ok()??;
    if level.set_block(
        host,
        pos,
        replanted,
        BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
    ) != Ok(true)
    {
        return None;
    }
    // Reserve one replanting item from the loot roll, including for crops that are their own seed.
    if let Some(index) = drops.iter().position(|stack| stack.item().id(host).owned_id() == seed) {
        let stack = drops.remove(index);
        if let Some(remaining) = stack.shrink(1) {
            drops.insert(index, remaining);
        }
    }
    for stack in drops {
        let _ = level.pop_resource(host, pos, stack);
    }
    let at = pos.map(|coordinate| f64::from(coordinate) + 0.5);
    level.play_sound(
        host,
        "minecraft:block.crop.break",
        at,
        SoundSource::Blocks,
        0.8,
        1.0,
        None,
    );
    Some(())
}

use crate::dev_compat::{OwnedResourceId as _};
