#![cfg(target_os = "linux")]

use compuse_agent::{
    Backend, BackendError, Capability, Command, ElementHandle, RawElement, RawSnapshot, Role,
};
use compuse_atspi::AtspiBackend;

fn application() -> String {
    std::env::var("COMPUSE_ATSPI_APP").unwrap_or_else(|_| "gtk3-widget-factory".to_owned())
}

fn first(snapshot: &RawSnapshot, test: impl Fn(&RawElement) -> bool) -> &RawElement {
    snapshot
        .elements
        .iter()
        .find(|element| test(element))
        .expect("the application shows a matching element")
}

fn same<'a>(snapshot: &'a RawSnapshot, element: &RawElement) -> &'a RawElement {
    first(snapshot, |other| other.handle == element.handle)
}

#[test]
#[ignore = "needs a desktop session with at-spi2-core and the target application running"]
fn toggles_a_checkbox_and_sets_an_entry_through_the_accessibility_bus() {
    let mut backend = AtspiBackend::attach(&application()).unwrap();
    let before = backend.snapshot().unwrap();
    assert!(before.elements.len() > 20);
    assert!(
        before
            .elements
            .iter()
            .all(|element| !element.is_password || element.value.is_none())
    );

    let checkbox = first(&before, |element| {
        element.role == Role::CheckBox
            && element.states.enabled
            && element.states.checked == Some(false)
    })
    .clone();
    backend
        .perform(Some(&checkbox.handle), &Command::Toggle)
        .unwrap();
    let entry = first(&before, |element| {
        element.role == Role::Edit
            && element.states.enabled
            && element.capabilities.contains(Capability::SetValue)
    })
    .clone();
    backend
        .perform(
            Some(&entry.handle),
            &Command::SetValue("compuse".to_owned()),
        )
        .unwrap();

    let after = backend.snapshot().unwrap();
    assert_eq!(same(&after, &checkbox).states.checked, Some(true));
    assert_eq!(same(&after, &entry).value.as_deref(), Some("compuse"));

    backend
        .perform(Some(&checkbox.handle), &Command::Toggle)
        .unwrap();
    backend
        .perform(
            Some(&entry.handle),
            &Command::SetValue(entry.value.clone().unwrap_or_default()),
        )
        .unwrap();
    let restored = backend.snapshot().unwrap();
    assert_eq!(same(&restored, &checkbox).states.checked, Some(false));
    assert_eq!(same(&restored, &entry).value, entry.value);
}

#[test]
#[ignore = "needs a desktop session with at-spi2-core and the target application running"]
fn a_vanished_element_reports_stale() {
    let mut backend = AtspiBackend::attach(&application()).unwrap();
    let snapshot = backend.snapshot().unwrap();
    let mut bytes = snapshot.elements[1].handle.as_bytes().to_vec();
    bytes.extend_from_slice(b"999999");
    let handle = ElementHandle::new(bytes);
    let error = backend
        .perform(Some(&handle), &Command::Toggle)
        .unwrap_err();
    assert_eq!(error, BackendError::StaleElement);
}
