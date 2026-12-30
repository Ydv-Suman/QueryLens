// Run explicitly on a machine with an unlocked OS credential store.
use querylens_core::state::keychain::{delete_password, get_password, store_password};
use std::process::Command;
use uuid::Uuid;

#[test]
#[ignore = "requires a live OS credential store"]
fn saved_password_survives_restart() {
    const TEST_ID: &str = "QUERYLENS_TEST_PROFILE_ID";
    if let Ok(value) = std::env::var(TEST_ID) {
        let id = Uuid::parse_str(&value).unwrap();
        assert_eq!(get_password(&id).unwrap().as_deref(), Some("first-🔑"));
        store_password(&id, "replacement-🔒").unwrap();
        return;
    }

    let id = Uuid::new_v4();
    store_password(&id, "first-🔑").unwrap();
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "saved_password_survives_restart"])
        .env(TEST_ID, id.to_string())
        .status();
    let updated = get_password(&id);
    delete_password(&id).unwrap();
    assert!(child.unwrap().success());
    assert_eq!(updated.unwrap().as_deref(), Some("replacement-🔒"));
    assert!(get_password(&id).unwrap().is_none());
}
