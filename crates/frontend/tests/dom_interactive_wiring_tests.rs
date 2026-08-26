#![cfg(target_arch = "wasm32")]

use frontend::components::header::Header;
use frontend::components::settings::SettingsModal;
use frontend::components::App;
use leptos::mount::mount_to;
use leptos::prelude::*;
use wasm_bindgen_test::*;
use web_sys::wasm_bindgen::JsCast;
use web_sys::{
    Document, HtmlElement, KeyboardEvent, KeyboardEventInit, MouseEvent, MouseEventInit,
};

wasm_bindgen_test_configure!(run_in_browser);

fn get_document() -> Document {
    web_sys::window()
        .expect("Window must be available in browser test")
        .document()
        .expect("Document must be available in browser test")
}

fn create_test_container() -> HtmlElement {
    let document = get_document();
    let container = document
        .create_element("div")
        .expect("Failed to create test container")
        .dyn_into::<HtmlElement>()
        .expect("Failed to cast to HtmlElement");
    container.set_attribute("id", "test-dom-root").unwrap();
    let body = document.body().expect("Document body must exist");
    body.append_child(&container).unwrap();
    container
}

fn create_click_event(bubbles: bool, cancelable: bool) -> MouseEvent {
    let init = MouseEventInit::new();
    init.set_bubbles(bubbles);
    init.set_cancelable(cancelable);
    MouseEvent::new_with_mouse_event_init_dict("click", &init).expect("Failed to create MouseEvent")
}

fn create_keyboard_event(key: &str, bubbles: bool, cancelable: bool) -> KeyboardEvent {
    let init = KeyboardEventInit::new();
    init.set_key(key);
    init.set_bubbles(bubbles);
    init.set_cancelable(cancelable);
    KeyboardEvent::new_with_keyboard_event_init_dict("keydown", &init)
        .expect("Failed to create KeyboardEvent")
}

#[wasm_bindgen_test]
fn test_header_tab_navigation_dom_event_dispatching() {
    let container = create_test_container();
    let active_tab = RwSignal::new("discover".to_string());
    let selected_tab = RwSignal::new(String::new());

    let on_tab_select = Callback::new(move |tab: String| {
        selected_tab.set(tab);
    });

    let _unmount = mount_to(container.clone(), move || {
        view! {
            <Header
                active_tab=active_tab
                on_tab_select=on_tab_select
            />
        }
    });

    let doc = get_document();
    let settings_tab_el = doc
        .query_selector("a[href='#settings']")
        .expect("Query selector failed")
        .expect("Settings tab link must be in DOM");

    let click_ev = create_click_event(true, true);
    settings_tab_el
        .dispatch_event(&click_ev)
        .expect("Failed to dispatch click event");

    assert_eq!(
        selected_tab.get(),
        "settings",
        "Clicking #settings tab link in DOM must invoke on_tab_select with 'settings'"
    );
    assert_eq!(
        active_tab.get(),
        "settings",
        "Clicking #settings tab link in DOM must update active_tab signal to 'settings'"
    );

    let schedule_tab_el = doc
        .query_selector("a[href='#schedule']")
        .expect("Query selector failed")
        .expect("Schedule tab link must be in DOM");

    let click_ev2 = create_click_event(true, true);
    schedule_tab_el
        .dispatch_event(&click_ev2)
        .expect("Failed to dispatch click event");

    assert_eq!(
        selected_tab.get(),
        "schedule",
        "Clicking #schedule tab link in DOM must invoke on_tab_select with 'schedule'"
    );
    assert_eq!(
        active_tab.get(),
        "schedule",
        "Clicking #schedule tab link in DOM must update active_tab signal to 'schedule'"
    );

    // Cleanup
    container.remove();
}

#[wasm_bindgen_test]
fn test_settings_modal_close_button_dom_event_dispatching() {
    let container = create_test_container();
    let close_count = RwSignal::new(0usize);
    let on_close = Callback::new(move |()| {
        close_count.update(|c| *c += 1);
    });

    let _unmount = mount_to(container.clone(), move || {
        view! {
            <SettingsModal on_close=on_close />
        }
    });

    let doc = get_document();
    let close_btn = doc
        .query_selector(".settings-close-btn")
        .expect("Query selector failed")
        .expect("Close button must be rendered in DOM");

    let click_ev = create_click_event(true, true);
    close_btn
        .dispatch_event(&click_ev)
        .expect("Failed to dispatch click event");

    assert_eq!(
        close_count.get(),
        1,
        "Clicking .settings-close-btn in DOM must trigger on_close callback"
    );

    container.remove();
}

#[wasm_bindgen_test]
fn test_settings_modal_cancel_button_dom_event_dispatching() {
    let container = create_test_container();
    let close_count = RwSignal::new(0usize);
    let on_close = Callback::new(move |()| {
        close_count.update(|c| *c += 1);
    });

    let _unmount = mount_to(container.clone(), move || {
        view! {
            <SettingsModal on_close=on_close />
        }
    });

    let doc = get_document();
    let cancel_btn = doc
        .query_selector(".settings-btn-secondary")
        .expect("Query selector failed")
        .expect("Cancel button must be rendered in DOM");

    let click_ev = create_click_event(true, true);
    cancel_btn
        .dispatch_event(&click_ev)
        .expect("Failed to dispatch click event");

    assert_eq!(
        close_count.get(),
        1,
        "Clicking .settings-btn-secondary (Cancel) in DOM must trigger on_close callback"
    );

    container.remove();
}

#[wasm_bindgen_test]
fn test_settings_modal_backdrop_click_and_card_propagation_dom_events() {
    let container = create_test_container();
    let close_count = RwSignal::new(0usize);
    let on_close = Callback::new(move |()| {
        close_count.update(|c| *c += 1);
    });

    let _unmount = mount_to(container.clone(), move || {
        view! {
            <SettingsModal on_close=on_close />
        }
    });

    let doc = get_document();
    let card_el = doc
        .query_selector(".settings-card")
        .expect("Query selector failed")
        .expect("Settings card must be in DOM");

    // Click inside the card should NOT trigger on_close because of stop_propagation
    let card_click = create_click_event(true, true);
    card_el
        .dispatch_event(&card_click)
        .expect("Failed to dispatch click on card");

    assert_eq!(
        close_count.get(),
        0,
        "Clicking within .settings-card in DOM must not trigger on_close"
    );

    // Click on the overlay backdrop directly SHOULD trigger on_close
    let overlay_el = doc
        .query_selector(".settings-overlay")
        .expect("Query selector failed")
        .expect("Settings overlay must be in DOM");

    let overlay_click = create_click_event(true, true);
    overlay_el
        .dispatch_event(&overlay_click)
        .expect("Failed to dispatch click on overlay");

    assert_eq!(
        close_count.get(),
        1,
        "Clicking .settings-overlay backdrop in DOM must trigger on_close"
    );

    container.remove();
}

#[wasm_bindgen_test]
fn test_settings_modal_escape_key_dom_event_dispatching() {
    let container = create_test_container();
    let close_count = RwSignal::new(0usize);
    let on_close = Callback::new(move |()| {
        close_count.update(|c| *c += 1);
    });

    let _unmount = mount_to(container.clone(), move || {
        view! {
            <SettingsModal on_close=on_close />
        }
    });

    let window = web_sys::window().expect("Window must exist");
    let escape_ev = create_keyboard_event("Escape", true, true);
    window
        .dispatch_event(&escape_ev)
        .expect("Failed to dispatch Escape keydown on window");

    assert_eq!(
        close_count.get(),
        1,
        "Dispatching Escape keydown event to window must trigger on_close callback"
    );

    container.remove();
}

#[wasm_bindgen_test]
fn test_app_shell_settings_modal_interactive_wiring_and_mounting() {
    let container = create_test_container();

    let _unmount = mount_to(container.clone(), move || {
        view! {
            <App initial_configured=true />
        }
    });

    let doc = get_document();

    // Initially Settings Modal is not mounted
    assert!(
        doc.query_selector(".settings-overlay").unwrap().is_none(),
        "Settings overlay should not be in DOM initially"
    );

    // Find and click the Settings navigation tab
    let settings_nav = doc
        .query_selector("a[href='#settings']")
        .expect("Query selector failed")
        .expect("Settings nav link must be in DOM");

    let click_ev = create_click_event(true, true);
    settings_nav
        .dispatch_event(&click_ev)
        .expect("Failed to dispatch click event");

    // Modal is now mounted in DOM
    let overlay = doc
        .query_selector(".settings-overlay")
        .expect("Query selector failed")
        .expect("Settings modal must be mounted in DOM after clicking Settings tab");
    assert!(
        overlay.class_list().contains("settings-overlay"),
        "Mounted element must have settings-overlay class"
    );

    // Dismiss modal by clicking close button in DOM
    let close_btn = doc
        .query_selector(".settings-close-btn")
        .expect("Query selector failed")
        .expect("Close button must be present in mounted modal");

    let close_click = create_click_event(true, true);
    close_btn
        .dispatch_event(&close_click)
        .expect("Failed to dispatch close click");

    // Modal is now unmounted from DOM
    assert!(
        doc.query_selector(".settings-overlay").unwrap().is_none(),
        "Settings modal must be unmounted from DOM after clicking close button"
    );

    container.remove();
}
