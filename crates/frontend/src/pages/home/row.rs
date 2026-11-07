//! Horizontal scroll row component for dashboard feeds with smooth navigation.

use crate::components::skeleton::ScheduleSkeleton;
use leptos::prelude::*;

/// Direction for scroll actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollDirection {
    Left,
    Right,
}

/// Default scroll step distance in pixels.
pub const DEFAULT_SCROLL_STEP: f64 = 300.0;

/// Distance threshold in pixels to consider mouse movement an intentional drag.
pub const DRAG_THRESHOLD: f64 = 5.0;

/// Pure function to determine if scroll distance qualifies as intentional drag.
pub fn is_drag_threshold_exceeded(start_x: f64, current_x: f64) -> bool {
    (start_x - current_x).abs() >= DRAG_THRESHOLD
}

/// Pure function to calculate new scroll offset clamped at zero.
pub fn calculate_drag_scroll_position(start_scroll_left: f64, start_x: f64, current_x: f64) -> f64 {
    (start_scroll_left + (start_x - current_x)).max(0.0)
}

/// Returns the computed DOM id for a row given title and optional explicit id.
pub fn compute_row_dom_id(title: &str, row_id: Option<&str>) -> String {
    row_id
        .map(ToString::to_string)
        .unwrap_or_else(|| title.to_lowercase().replace(' ', "-"))
}

/// Pure function to calculate scroll step delta given direction and step size.
pub fn calculate_scroll_step(direction: ScrollDirection, step_size: f64) -> f64 {
    match direction {
        ScrollDirection::Left => -step_size.abs(),
        ScrollDirection::Right => step_size.abs(),
    }
}

/// Pure function mapping keyboard keys to horizontal scroll delta in pixels.
pub fn key_to_scroll_delta(key: &str) -> Option<f64> {
    match key {
        "ArrowLeft" => Some(-150.0),
        "ArrowRight" => Some(150.0),
        "PageUp" => Some(-450.0),
        "PageDown" => Some(450.0),
        "Home" => Some(-10000.0),
        "End" => Some(10000.0),
        _ => None,
    }
}

/// Pure state machine governing pointer drag-scrolling and click suppression.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum DragScrollState {
    #[default]
    Idle,
    PointerDown {
        start_x: f64,
        start_scroll_left: f64,
    },
    Dragging {
        start_x: f64,
        start_scroll_left: f64,
        current_scroll_left: f64,
    },
}

impl DragScrollState {
    pub fn new() -> Self {
        Self::Idle
    }

    pub fn is_dragging(&self) -> bool {
        matches!(self, Self::Dragging { .. })
    }

    pub fn handle_pointer_down(&mut self, x: f64, scroll_left: f64) {
        *self = Self::PointerDown {
            start_x: x,
            start_scroll_left: scroll_left,
        };
    }

    /// Handles pointer movement. If distance exceeds DRAG_THRESHOLD, transitions to Dragging
    /// and returns the target scroll_left position.
    pub fn handle_pointer_move(&mut self, x: f64) -> Option<f64> {
        match *self {
            Self::PointerDown {
                start_x,
                start_scroll_left,
            } => {
                if is_drag_threshold_exceeded(start_x, x) {
                    let new_scroll = calculate_drag_scroll_position(start_scroll_left, start_x, x);
                    *self = Self::Dragging {
                        start_x,
                        start_scroll_left,
                        current_scroll_left: new_scroll,
                    };
                    Some(new_scroll)
                } else {
                    None
                }
            }
            Self::Dragging {
                start_x,
                start_scroll_left,
                ref mut current_scroll_left,
            } => {
                let new_scroll = calculate_drag_scroll_position(start_scroll_left, start_x, x);
                *current_scroll_left = new_scroll;
                Some(new_scroll)
            }
            Self::Idle => None,
        }
    }

    /// Completes the pointer interaction. Returns whether a drag occurred (to suppress click).
    pub fn handle_pointer_up(&mut self) -> bool {
        let was_dragging = self.is_dragging();
        *self = Self::Idle;
        was_dragging
    }

    pub fn handle_pointer_leave(&mut self) -> bool {
        self.handle_pointer_up()
    }
}

/// Returns the accessible aria label for the scroll container region.
pub fn compute_scroll_container_aria_label(title: &str) -> String {
    format!("{title} scroll container")
}

/// Helper to read scroll_left from a container NodeRef.
#[allow(unused_variables)]
pub fn get_container_scroll_left(container: &NodeRef<leptos::html::Div>) -> f64 {
    #[cfg(target_arch = "wasm32")]
    if let Some(el) = container.get() {
        return el.scroll_left() as f64;
    }
    0.0
}

/// Helper to adjust scroll position on a container NodeRef.
#[allow(unused_variables)]
pub fn scroll_container_by(container: &NodeRef<leptos::html::Div>, delta: f64) {
    #[cfg(target_arch = "wasm32")]
    if let Some(el) = container.get() {
        let current = el.scroll_left() as f64;
        el.set_scroll_left((current + delta).max(0.0) as i32);
    }
}

/// Helper to set scroll position on a container NodeRef.
#[allow(unused_variables)]
pub fn scroll_container_to(container: &NodeRef<leptos::html::Div>, target_x: f64) {
    #[cfg(target_arch = "wasm32")]
    if let Some(el) = container.get() {
        el.set_scroll_left(target_x.max(0.0) as i32);
    }
}

/// Adjusts scroll position to the left by DEFAULT_SCROLL_STEP.
pub fn handle_scroll_prev(container: &NodeRef<leptos::html::Div>) {
    let delta = calculate_scroll_step(ScrollDirection::Left, DEFAULT_SCROLL_STEP);
    scroll_container_by(container, delta);
}

/// Adjusts scroll position to the right by DEFAULT_SCROLL_STEP.
pub fn handle_scroll_next(container: &NodeRef<leptos::html::Div>) {
    let delta = calculate_scroll_step(ScrollDirection::Right, DEFAULT_SCROLL_STEP);
    scroll_container_by(container, delta);
}

/// Handles keyboard arrow and paging navigation.
pub fn handle_scroll_keydown(container: &NodeRef<leptos::html::Div>, key: &str) -> Option<f64> {
    if let Some(delta) = key_to_scroll_delta(key) {
        scroll_container_by(container, delta);
        Some(delta)
    } else {
        None
    }
}

/// Initiates drag-scrolling state on pointer down.
pub fn handle_scroll_pointer_down(
    drag_state: RwSignal<DragScrollState>,
    client_x: f64,
    scroll_left: f64,
) {
    drag_state.update(|s| s.handle_pointer_down(client_x, scroll_left));
}

/// Updates drag-scrolling position on pointer move.
pub fn handle_scroll_pointer_move(
    drag_state: RwSignal<DragScrollState>,
    container: &NodeRef<leptos::html::Div>,
    client_x: f64,
) -> Option<f64> {
    let mut maybe_new_scroll = None;
    drag_state.update(|s| {
        maybe_new_scroll = s.handle_pointer_move(client_x);
    });
    if let Some(new_scroll) = maybe_new_scroll {
        scroll_container_to(container, new_scroll);
    }
    maybe_new_scroll
}

/// Completes drag-scrolling on pointer up and returns whether click should be suppressed.
pub fn handle_scroll_pointer_up(drag_state: RwSignal<DragScrollState>) -> bool {
    let mut was_dragging = false;
    drag_state.update(|s| {
        was_dragging = s.handle_pointer_up();
    });
    was_dragging
}

/// Completes drag-scrolling on pointer leave.
pub fn handle_scroll_pointer_leave(drag_state: RwSignal<DragScrollState>) -> bool {
    let mut was_dragging = false;
    drag_state.update(|s| {
        was_dragging = s.handle_pointer_leave();
    });
    was_dragging
}

/// Context wrapper for drag-scroll click suppression latch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DragClickSuppression(pub RwSignal<bool>);

/// Consumes the drag click suppression flag, resetting it to false and returning whether suppression was active.
pub fn consume_drag_click_suppression(suppress_signal: RwSignal<bool>) -> bool {
    let should_suppress = suppress_signal.get_untracked();
    if should_suppress {
        suppress_signal.set(false);
    }
    should_suppress
}

/// Pure helper for keydown event handling on the row container.
pub fn handle_row_keydown_event(container: &NodeRef<leptos::html::Div>, key: &str) -> bool {
    handle_scroll_keydown(container, key).is_some()
}

/// Helper handling pointer down on the row scroll container.
pub fn handle_row_mousedown(
    drag_state: RwSignal<DragScrollState>,
    suppress_next_click: RwSignal<bool>,
    container: &NodeRef<leptos::html::Div>,
    client_x: f64,
) {
    suppress_next_click.set(false);
    handle_scroll_pointer_down(drag_state, client_x, get_container_scroll_left(container));
}

/// Helper handling pointer move on the row scroll container.
pub fn handle_row_mousemove(
    drag_state: RwSignal<DragScrollState>,
    container: &NodeRef<leptos::html::Div>,
    client_x: f64,
) -> Option<f64> {
    handle_scroll_pointer_move(drag_state, container, client_x)
}

/// Helper handling pointer up on the row scroll container.
pub fn handle_row_mouseup(
    drag_state: RwSignal<DragScrollState>,
    suppress_next_click: RwSignal<bool>,
) -> bool {
    let was_dragging = handle_scroll_pointer_up(drag_state);
    if was_dragging {
        suppress_next_click.set(true);
    }
    was_dragging
}

/// Helper handling pointer leave on the row scroll container.
pub fn handle_row_mouseleave(
    drag_state: RwSignal<DragScrollState>,
    suppress_next_click: RwSignal<bool>,
) -> bool {
    let was_dragging = handle_scroll_pointer_leave(drag_state);
    suppress_next_click.set(false);
    was_dragging
}

/// Helper handling container click to consume suppression.
pub fn handle_row_click(suppress_next_click: RwSignal<bool>) -> bool {
    consume_drag_click_suppression(suppress_next_click)
}

/// Horizontal scroll row component displaying pure cards or skeleton placeholders.
#[component]
pub fn HorizontalRow(
    #[prop(into)] title: String,
    #[prop(into, optional)] row_id: Option<String>,
    #[prop(optional)] is_loading: bool,
    #[prop(default = 5)] skeleton_count: usize,
    #[prop(optional)] suppress_next_click: Option<RwSignal<bool>>,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    let row_dom_id = compute_row_dom_id(&title, row_id.as_deref());

    let row_title = title.clone();
    let scroll_label = compute_scroll_container_aria_label(&title);

    let scroll_container_ref = NodeRef::<leptos::html::Div>::new();
    let drag_state = RwSignal::new(DragScrollState::new());
    let suppress_next_click = suppress_next_click.unwrap_or_else(|| RwSignal::new(false));

    provide_context(DragClickSuppression(suppress_next_click));

    let on_prev_click = move |_| handle_scroll_prev(&scroll_container_ref);
    let on_next_click = move |_| handle_scroll_next(&scroll_container_ref);
    #[rustfmt::skip]
    let on_keydown = move |ev: leptos::web_sys::KeyboardEvent| { if handle_row_keydown_event(&scroll_container_ref, &ev.key()) { ev.prevent_default(); } };
    #[rustfmt::skip]
    let on_mousedown = move |ev: leptos::web_sys::MouseEvent| handle_row_mousedown(drag_state, suppress_next_click, &scroll_container_ref, ev.client_x() as f64);
    #[rustfmt::skip]
    let on_mousemove = move |ev: leptos::web_sys::MouseEvent| { let _ = handle_row_mousemove(drag_state, &scroll_container_ref, ev.client_x() as f64); };
    #[rustfmt::skip]
    let on_mouseup = move |_| { let _ = handle_row_mouseup(drag_state, suppress_next_click); };
    #[rustfmt::skip]
    let on_mouseleave = move |_| { let _ = handle_row_mouseleave(drag_state, suppress_next_click); };

    #[cfg(target_arch = "wasm32")]
    {
        Effect::new(move |_| {
            if let Some(el) = scroll_container_ref.get() {
                use leptos::wasm_bindgen::closure::Closure;
                use leptos::wasm_bindgen::JsCast;
                let listener = Closure::<dyn FnMut(leptos::web_sys::MouseEvent)>::new(
                    move |ev: leptos::web_sys::MouseEvent| {
                        if consume_drag_click_suppression(suppress_next_click) {
                            ev.stop_immediate_propagation();
                            ev.prevent_default();
                        }
                    },
                );
                let _ = el.add_event_listener_with_callback_and_bool(
                    "click",
                    listener.as_ref().unchecked_ref(),
                    true,
                );
                struct CleanupState {
                    el: leptos::web_sys::HtmlDivElement,
                    listener: Closure<dyn FnMut(leptos::web_sys::MouseEvent)>,
                }
                unsafe impl Send for CleanupState {}
                unsafe impl Sync for CleanupState {}

                impl CleanupState {
                    fn run(self) {
                        let _ = self.el.remove_event_listener_with_callback_and_bool(
                            "click",
                            self.listener.as_ref().unchecked_ref(),
                            true,
                        );
                    }
                }

                let cleanup_state = CleanupState { el, listener };
                on_cleanup(move || {
                    cleanup_state.run();
                });
            }
        });
    }

    #[rustfmt::skip]
    let on_container_click = move |ev: leptos::web_sys::MouseEvent| { if handle_row_click(suppress_next_click) { ev.stop_propagation(); } };

    view! {
        <section
            class="horizontal-row"
            id=row_dom_id.clone()
            aria-label=row_title.clone()
        >
            <div class="row-header">
                <h2 class="row-title">{row_title.clone()}</h2>
                <div class="row-controls">
                    <button
                        type="button"
                        class="scroll-btn scroll-prev"
                        aria-label=format!("Scroll {title} left")
                        tabindex="0"
                        on:click=on_prev_click
                    >
                        "‹"
                    </button>
                    <button
                        type="button"
                        class="scroll-btn scroll-next"
                        aria-label=format!("Scroll {title} right")
                        tabindex="0"
                        on:click=on_next_click
                    >
                        "›"
                    </button>
                </div>
            </div>

            <div
                node_ref=scroll_container_ref
                class="scroll-container"
                tabindex="0"
                role="region"
                aria-label=scroll_label
                on:keydown=on_keydown
                on:mousedown=on_mousedown
                on:mousemove=on_mousemove
                on:mouseup=on_mouseup
                on:mouseleave=on_mouseleave
                on:click=on_container_click
            >
                {if is_loading {
                    view! {
                        <div class="row-skeletons" style="display: flex; gap: 1rem; width: 100%;">
                            {(0..skeleton_count).map(|_| {
                                view! {
                                    <div class="scroll-card-wrapper">
                                        <ScheduleSkeleton />
                                    </div>
                                }
                            }).collect_view()}
                        </div>
                    }.into_any()
                } else if let Some(ch) = children {
                    ch().into_any()
                } else {
                    view! { <div class="empty-row" /> }.into_any()
                }}
            </div>
        </section>
    }
}

/// Interactive test driver for simulating HorizontalRow user interactions.
pub struct HorizontalRowDriver {
    pub container_ref: NodeRef<leptos::html::Div>,
    pub drag_state: RwSignal<DragScrollState>,
    pub suppress_next_click: RwSignal<bool>,
}

impl HorizontalRowDriver {
    pub fn new(suppress_next_click: RwSignal<bool>) -> Self {
        Self {
            container_ref: NodeRef::new(),
            drag_state: RwSignal::new(DragScrollState::new()),
            suppress_next_click,
        }
    }
    pub fn click_prev(&self) {
        handle_scroll_prev(&self.container_ref);
    }
    pub fn click_next(&self) {
        handle_scroll_next(&self.container_ref);
    }
    pub fn keydown(&self, key: &str) -> bool {
        handle_row_keydown_event(&self.container_ref, key)
    }
    pub fn pointer_down(&self, client_x: f64) {
        handle_row_mousedown(
            self.drag_state,
            self.suppress_next_click,
            &self.container_ref,
            client_x,
        );
    }
    pub fn pointer_move(&self, client_x: f64) -> Option<f64> {
        handle_row_mousemove(self.drag_state, &self.container_ref, client_x)
    }
    pub fn pointer_up(&self) -> bool {
        handle_row_mouseup(self.drag_state, self.suppress_next_click)
    }
    pub fn pointer_leave(&self) -> bool {
        handle_row_mouseleave(self.drag_state, self.suppress_next_click)
    }
    pub fn click_container(&self) -> bool {
        handle_row_click(self.suppress_next_click)
    }
}
