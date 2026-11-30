fn hook(
    level: &sunrise_client::health::DamageLevel<'_>,
    hurting: sunrise_client::health::Hurting<'_>,
) -> core::ops::ControlFlow<bool> {
    use core::ops::ControlFlow::{Break, Continue};
    use sunrise_client::{
        health::Hurting,
        mobs::{DamageKind, Who},
    };

    let Hurting::Mob(pet, source) = hurting else {
        return Continue(());
    };
    let attack = level.attack();
    if level.client_side()
        || !pet.extra.tame
        || !attack.player_uuid.is_some_and(|owner| pet.extra.owner == Some(owner))
    {
        return Continue(());
    }

    let melee = matches!(
        source.kind,
        DamageKind::PlayerAttack | DamageKind::MaceSmash | DamageKind::Spear
    ) && source.attacker == Some(Who::Player);
    let projectile = attack.projectile.is_some()
        && (source.is_projectile()
            || matches!(source.kind, DamageKind::Fireworks | DamageKind::IndirectMagic));

    if melee || projectile {
        Break(true)
    } else {
        Continue(())
    }
}
