use super::*;

#[test]
fn ftb_catalog_is_filtered_sorted_and_versioned() {
    assert!(id("0").is_err() && id("01").is_err());
    let ids = index(&json!({"packs":[5,2,5,7]})).unwrap();
    assert_eq!(ids, [5, 2, 7]);
    let mut catalog = Catalog {
        ids,
        ..Default::default()
    };
    for (id, name, plays) in [(5, "Pack 10", 11), (2, "Pack 2", 22), (7, "Other", 55)] {
        catalog.projects.insert(id,json!({"id":id,"name":name,"plays":plays,"description":"# Example","versions":[{"id":1,"name":"1"},{"id":2,"name":"2"}]}));
    }
    assert_eq!(
        catalog
            .page(&PackState::default(), "pack", "name", 0)
            .projects[0]
            .id,
        "2"
    );
    assert_eq!(
        catalog.page(&PackState::default(), "", "plays", 0).projects[0].id,
        "7"
    );
    assert_eq!(
        catalog
            .page(&PackState::default(), "", "catalog", 0)
            .projects[0]
            .id,
        "5"
    );
    let versions = versions(&catalog.projects[&5]);
    assert!(versions[0].recommended);
    assert_eq!(versions[0].id, "2");
    assert_eq!(plain_description("# Example"), "Example");
    assert_eq!(
        plain_description("* Elm\n* **Oak**\n\n[Map](https://example.org/map)"),
        "Elm\nOak\nMap"
    );
}
