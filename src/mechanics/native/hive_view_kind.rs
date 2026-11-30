fn hive_view_kind(target: Target) -> std::ops::ControlFlow<Option<EntityTypeKey>> {
    use strangely_charming::mechanics::hive_menu::{self, LEGACY_VIEW_KIND, VIEW};

    if let Target::General(id) = target
        && hive_menu::is_view(id)
    {
        // The older preview engine cannot resolve general entity kinds.
        // Use a marker key for capability lookup when this view has no key.
        let key = mod_api::__private::resolved_entity_type_key(VIEW)
            .or_else(|| mod_api::__private::resolved_entity_type_key(LEGACY_VIEW_KIND));
        std::ops::ControlFlow::Break(key)
    } else {
        std::ops::ControlFlow::Continue(())
    }
}
