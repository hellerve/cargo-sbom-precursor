use cargo_sbom_precursor::{Error, Sbom, SbomDependencyType, SbomExt, SbomTargetKind};

// Written by `cargo +nightly build -Z sbom` (1.95.0-nightly) for the binary `app` in a workspace
// where `app` has a build script using `gen`, a proc-macro `mac`, and depends on `util` with the
// `extra` feature, while `gen` depends on `util` without it. Absolute paths are replaced.
const WORKSPACE: &str = include_str!("fixtures/workspace.cargo-sbom.json");

fn workspace() -> Sbom {
    Sbom::from_slice(WORKSPACE.as_bytes()).unwrap()
}

fn with(edit: impl FnOnce(&mut serde_json::Value)) -> Result<Sbom, Error> {
    let mut json: serde_json::Value = serde_json::from_str(WORKSPACE).unwrap();
    edit(&mut json);
    Sbom::from_slice(&serde_json::to_vec(&json).unwrap())
}

// cargo's types do not implement `PartialEq`, so values are compared in their JSON form.
fn json(value: &impl serde::Serialize) -> serde_json::Value {
    serde_json::to_value(value).unwrap()
}

#[test]
fn reads_cargo_output() {
    let precursor = workspace();
    let root = precursor.root_crate();
    assert_eq!(root.id.to_string(), "path+file:///path/to/ws/app#0.1.0");
    assert!(matches!(root.kind, SbomTargetKind::Bin));
    assert!(!precursor.target.is_empty());
    assert_eq!(precursor.rustc.version, "1.95.0-nightly");

    let deps: Vec<_> = root
        .dependencies
        .iter()
        .map(|dep| (json(&precursor.crates[dep.index.0].kind), dep.kind))
        .collect();
    assert_eq!(
        deps,
        [
            (
                serde_json::json!(["custom-build"]),
                SbomDependencyType::Build
            ),
            (serde_json::json!(["proc-macro"]), SbomDependencyType::Build),
            (serde_json::json!(["lib"]), SbomDependencyType::Normal),
        ]
    );
}

#[test]
fn package_can_appear_with_different_features() {
    let precursor = workspace();
    let util: Vec<_> = precursor
        .crates
        .iter()
        .filter(|krate| krate.id.to_string() == "path+file:///path/to/ws/util#0.2.0")
        .map(|krate| krate.features.clone())
        .collect();
    assert_eq!(util, [vec![], vec!["extra".to_owned()]]);
}

#[test]
fn round_trips() {
    let original: serde_json::Value = serde_json::from_str(WORKSPACE).unwrap();
    assert_eq!(json(&workspace()), original);
}

#[test]
fn ignores_unknown_fields() {
    let precursor = with(|json| {
        json["future_field"] = true.into();
        json["crates"][0]["future_field"] = 1.into();
    });
    assert_eq!(json(&precursor.unwrap()), json(&workspace()));
}

#[test]
fn rejects_unknown_dependency_kinds() {
    let precursor = with(|json| json["crates"][0]["dependencies"][0]["kind"] = "dev".into());
    assert!(matches!(precursor, Err(Error::Json(_))));
}

#[test]
fn accepts_missing_commit_hash() {
    let precursor = with(|json| json["rustc"]["commit_hash"] = serde_json::Value::Null);
    assert_eq!(precursor.unwrap().rustc.commit_hash, None);
}

#[test]
fn rejects_other_versions() {
    let precursor = with(|json| json["version"] = 2.into());
    assert!(matches!(precursor, Err(Error::UnsupportedVersion(2))));
}

#[test]
fn rejects_out_of_bounds_indices() {
    let root = with(|json| json["root"] = 99.into());
    assert!(matches!(root, Err(Error::InvalidIndex(99))));
    let dep = with(|json| json["crates"][0]["dependencies"][0]["index"] = 99.into());
    assert!(matches!(dep, Err(Error::InvalidIndex(99))));
}
