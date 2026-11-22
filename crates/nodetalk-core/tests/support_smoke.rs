mod support;

#[test]
fn temp_dir_is_created_and_removed() {
    let path = {
        let dir = support::TempDir::new("nt-support");
        assert!(dir.path().is_dir());
        dir.path().to_path_buf()
    };
    assert!(!path.exists());
}

#[test]
fn fixtures_dir_points_into_the_crate() {
    assert!(support::fixtures_dir().ends_with("crates/nodetalk-core/tests/fixtures"));
}
