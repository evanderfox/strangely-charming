//! Keep old block numeric states readable by existing saves while removing player access.

pub fn is_retired(id: &str) -> bool {
    let Some(path) = id.strip_prefix("strangely_charming:") else { return false; };
    matches!(path, "return_keystone" | "yellow_terracotta_column" | "temple_ashlar_gem_eye"
        | "temple_ashlar_eye" | "calcite_pillar" | "calcite_slab" | "calcite_stairs")
        || (path.starts_with("temple_ashlar_") && path.ends_with("_arrow"))
        || path.starts_with("cut_calcite")
        || path.starts_with("polished_calcite")
}
