fn hive_client_container(
    game: &Game<'_>,
    block: &str,
    container: &mut Option<ModContainer>,
    _result: (),
) {
    use strangely_charming::mechanics::hive::HIVE;

    // The client needs to associate the screen with the hive it was opened
    // for. Its real block entity and stored tool stay on the server.
    if block == HIVE && game.remote_menu().1 == HIVE {
        *container = Some(ModContainer {
            slots: 1,
            inputs: vec![0],
            outputs: vec![0],
            menu: Some(HIVE.to_owned()),
            ..Default::default()
        });
    }
}
