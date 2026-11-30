fn dragon_view(game: &Game<'_>, mut players: Vec<FightPlayer>) -> Vec<FightPlayer> {
    if !strangely_charming::mechanics::take_dragon_combat_view() {
        return players;
    }
    players.retain(|player| {
        let effects = match player.who {
            FightWho::Host => Some(&game.potions.effects),
            FightWho::Guest(conn) => game.lan.as_ref().and_then(|lan| {
                lan.hub
                    .guests
                    .iter()
                    .find(|guest| guest.conn == conn)
                    .map(|guest| &guest.effects)
            }),
        };
        !effects
            .and_then(|effects| effects.get("invisibility"))
            .is_some_and(|effect| {
                effect.amplifier == strangely_charming::mechanics::GREATER_AMPLIFIER
            })
    });
    players
}
