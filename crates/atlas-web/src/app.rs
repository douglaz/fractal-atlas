use std::cell::{Cell, RefCell};
use std::rc::Rc;

use atlas_core::{
    BITS_PER_STOP, DeriveInfo, L1_COUNT, L2_COUNT, L3_COUNT, RouteStop, World, derive_keys,
};
use sha2::{Digest, Sha256};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{
    CanvasRenderingContext2d, Document, Element, HtmlButtonElement, HtmlCanvasElement, HtmlElement,
    HtmlInputElement, PointerEvent, Window,
};

use crate::camera::{Camera, Frame};
use crate::renderer::{MapRenderer, RenderView};
use crate::tile::MapPath;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AppMode {
    Bury,
    Test,
}

#[derive(Debug, Clone)]
struct LockedVault {
    stop_count: usize,
    /// Authenticated key-binding tag + masked secret held strictly in RAM for the memory test.
    key_tag_hex: String,
    masked_secret: Vec<u8>,
}

struct Gesture {
    id: i32,
    start: [f64; 2],
    last: [f64; 2],
    dragging: bool,
}

impl Gesture {
    fn advance(&mut self, to: [f64; 2]) -> Option<[f64; 2]> {
        self.dragging |= (to[0] - self.start[0]).hypot(to[1] - self.start[1]) > 6.0;
        self.dragging.then(|| std::mem::replace(&mut self.last, to))
    }
}

struct AppState {
    window: Window,
    document: Document,
    canvas: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
    world: World,
    renderer: MapRenderer,
    mode: AppMode,
    level: u8,
    r_idx: Option<u8>,
    d_idx: Option<u8>,
    b_idx: Option<u8>,
    hover_idx: Option<u8>,
    show_labels: bool,
    stops: Vec<RouteStop>,
    test_stops: Vec<RouteStop>,
    locked_vault: Option<LockedVault>,
    derive_seq: u32,
    frame: Frame,
    camera: Camera,
    gesture: Option<Gesture>,
    draw_pending: bool,
}

impl AppState {
    fn active_stops(&self) -> &[RouteStop] {
        match self.mode {
            AppMode::Bury => &self.stops,
            AppMode::Test => &self.test_stops,
        }
    }

    fn active_stops_mut(&mut self) -> &mut Vec<RouteStop> {
        match self.mode {
            AppMode::Bury => &mut self.stops,
            AppMode::Test => &mut self.test_stops,
        }
    }

    fn resize(&mut self) {
        let rect = self.canvas.get_bounding_client_rect();
        self.frame = Frame {
            width: rect.width().max(1.0),
            height: rect.height().max(1.0),
        };
        let dpr = self.window.device_pixel_ratio().clamp(1.0, 2.0);
        self.canvas
            .set_width((self.frame.width * dpr).round() as u32);
        self.canvas
            .set_height((self.frame.height * dpr).round() as u32);
        self.draw();
    }

    fn draw(&mut self) {
        let stops = self.active_stops().to_vec();
        let path = match (self.level, self.r_idx, self.d_idx, self.b_idx) {
            (2, Some(r), _, _) => Some(MapPath::Region(r)),
            (3, Some(r), Some(d), _) => Some(MapPath::District(r, d)),
            (4, Some(r), Some(d), Some(b)) => Some(MapPath::Scene(r, d, b)),
            _ => None,
        };
        self.renderer.render(RenderView {
            document: &self.document,
            ctx: &self.ctx,
            world: &self.world,
            path,
            hover_idx: self.hover_idx,
            show_labels: self.show_labels,
            stops: &stops,
            frame: self.frame,
            camera: self.camera,
            moving: self
                .gesture
                .as_ref()
                .is_some_and(|gesture| gesture.dragging),
            pixel_scale: [
                f64::from(self.canvas.width()) / self.frame.width,
                f64::from(self.canvas.height()) / self.frame.height,
            ],
        });
    }

    fn pointer_position(&self, event: &PointerEvent) -> [f64; 2] {
        let rect = self.canvas.get_bounding_client_rect();
        [
            f64::from(event.client_x()) - rect.left(),
            f64::from(event.client_y()) - rect.top(),
        ]
    }

    fn hover(&mut self, point: [f64; 2]) {
        let hit = self.renderer.hit_test(point);
        if hit != self.hover_idx {
            self.hover_idx = hit;
            self.draw();
        }
    }

    fn enter(&mut self, level: u8) {
        self.level = level;
        self.camera = Camera::parachute(level);
        self.hover_idx = None;
        if let Some(gesture) = self.gesture.take() {
            let _ = self.canvas.release_pointer_capture(gesture.id);
        }
        let _ = self.canvas.class_list().remove_1("dragging");
    }

    fn drag(&mut self, id: i32, to: [f64; 2]) -> bool {
        let Some(gesture) = self.gesture.as_mut().filter(|gesture| gesture.id == id) else {
            return false;
        };
        if let Some(from) = gesture.advance(to) {
            self.camera.drag(self.frame, from, to);
            self.hover_idx = None;
            let _ = self.canvas.class_list().add_1("dragging");
        }
        gesture.dragging
    }

    fn select(&mut self, index: u8) -> bool {
        match self.level {
            1 => {
                self.r_idx = Some(index);
                self.enter(2);
            }
            2 => {
                self.d_idx = Some(index);
                self.enter(3);
            }
            3 => {
                self.b_idx = Some(index);
                self.enter(4);
            }
            _ => {
                if let (Some(r), Some(d), Some(b)) = (self.r_idx, self.d_idx, self.b_idx) {
                    let stop = RouteStop {
                        r_idx: r,
                        d_idx: d,
                        b_idx: b,
                        o_idx: index,
                    };
                    let route = self.active_stops_mut();
                    if let Some(pos) = route.iter().position(|&item| item == stop) {
                        route.remove(pos);
                    } else {
                        route.push(stop);
                    }
                    return true;
                }
            }
        }
        false
    }

    fn change_world(&mut self, seed: &str) -> bool {
        if self.world.salt() == World::normalize_salt(seed) {
            return false;
        }
        self.world = World::new(seed);
        self.stops.clear();
        self.test_stops.clear();
        self.enter(1);
        self.r_idx = None;
        self.d_idx = None;
        self.b_idx = None;
        self.renderer.change_world();
        get_el(&self.document, "test-status").set_text_content(Some(
            "Select your anchors in this world, then choose Dig Here.",
        ));
        true
    }

    fn extra_passphrase(&self) -> String {
        get_input(&self.document, "extra-pass").value()
    }
}

pub fn mount() -> Result<(), wasm_bindgen::JsValue> {
    let window = web_sys::window().expect("global window must exist in browser; qed");
    let document = window.document().expect("window document must exist; qed");
    let canvas: HtmlCanvasElement = get_el(&document, "world-canvas")
        .dyn_into()
        .expect("#world-canvas must be a canvas; qed");
    let ctx: CanvasRenderingContext2d = canvas
        .get_context("2d")?
        .expect("2d context must be available; qed")
        .dyn_into()?;
    let world = World::new(&get_input(&document, "salt-input").value());

    let state = Rc::new(RefCell::new(AppState {
        window: window.clone(),
        document: document.clone(),
        canvas: canvas.clone(),
        ctx,
        world,
        renderer: MapRenderer::default(),
        mode: AppMode::Bury,
        level: 1,
        r_idx: None,
        d_idx: None,
        b_idx: None,
        hover_idx: None,
        show_labels: false,
        stops: Vec::new(),
        test_stops: Vec::new(),
        locked_vault: None,
        derive_seq: 0,
        frame: Frame {
            width: 960.0,
            height: 510.0,
        },
        camera: Camera::parachute(1),
        gesture: None,
        draw_pending: false,
    }));

    let on_load = {
        let state = Rc::downgrade(&state);
        let window = window.clone();
        let pending = Rc::new(Cell::new(false));
        Closure::<dyn FnMut()>::new(move || {
            if pending.replace(true) {
                return;
            }
            let state = state.clone();
            let pending = Rc::clone(&pending);
            let repaint = Closure::once_into_js(move || {
                pending.set(false);
                if let Some(state) = state.upgrade() {
                    state.borrow_mut().draw();
                }
            });
            if window
                .request_animation_frame(repaint.unchecked_ref())
                .is_err()
            {
                let _ = repaint
                    .unchecked_ref::<js_sys::Function>()
                    .call0(&wasm_bindgen::JsValue::NULL);
            }
        })
        .into_js_value()
    };
    state
        .borrow_mut()
        .renderer
        .set_icon_load_callback(on_load.unchecked_into());
    wire_events(&state);

    {
        let mut s = state.borrow_mut();
        s.resize();
    }
    sync_ui(&state);

    Ok(())
}

fn wire_events(state: &Rc<RefCell<AppState>>) {
    let (window, document, canvas) = {
        let s = state.borrow();
        (s.window.clone(), s.document.clone(), s.canvas.clone())
    };

    // Resize
    {
        let st = Rc::clone(state);
        let cb = Closure::<dyn FnMut()>::new(move || st.borrow_mut().resize());
        let _ = window.add_event_listener_with_callback("resize", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    wire_pointer_events(state, &canvas);

    // Up button
    bind_click(&document, "btn-back", state, |st| {
        {
            let mut s = st.borrow_mut();
            if s.level > 1 {
                let parent = s.level - 1;
                s.enter(parent);
            }
        }
        sync_ui(st);
    });

    bind_click(&document, "btn-redrop", state, |st| {
        let mut s = st.borrow_mut();
        let level = s.level;
        s.enter(level);
        s.draw();
    });

    // Labels toggle
    bind_click(&document, "btn-labels", state, |st| {
        {
            let mut s = st.borrow_mut();
            s.show_labels = !s.show_labels;
        }
        sync_ui(st);
    });

    // Explore button
    bind_click(&document, "btn-explore", state, |st| {
        {
            let mut s = st.borrow_mut();
            let now = js_sys::Date::now() as u64;
            let h = Sha256::digest(format!("{}|{now}", s.world.salt()).as_bytes());
            s.r_idx = Some(h[0] % L1_COUNT as u8);
            s.d_idx = Some(h[1] % L2_COUNT as u8);
            s.b_idx = Some(h[2] % L3_COUNT as u8);
            s.enter(4);
        }
        sync_ui(st);
    });

    // Mode tabs
    bind_click(&document, "tab-bury", state, |st| {
        st.borrow_mut().mode = AppMode::Bury;
        sync_ui(st);
        schedule_derive(st);
    });
    bind_click(&document, "tab-test", state, |st| {
        st.borrow_mut().mode = AppMode::Test;
        sync_ui(st);
        schedule_derive(st);
    });

    // Universe salt input
    {
        let st = Rc::clone(state);
        let input = get_input(&document, "salt-input");
        let cb = Closure::<dyn FnMut()>::new(move || {
            {
                let mut s = st.borrow_mut();
                let seed = get_input(&s.document, "salt-input").value();
                if !s.change_world(&seed) {
                    return;
                }
            }
            sync_ui(&st);
            schedule_derive(&st);
        });
        let _ = input.add_event_listener_with_callback("input", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // Random planet button
    bind_click(&document, "btn-random-salt", state, |st| {
        {
            let mut s = st.borrow_mut();
            let mut bytes = [0; 16];
            if s.window
                .crypto()
                .and_then(|crypto| crypto.get_random_values_with_u8_array(&mut bytes))
                .is_err()
            {
                get_el(&s.document, "hud-step")
                    .set_text_content(Some("Random seed unavailable. Enter a world seed."));
                return;
            }
            let seed = hex::encode(bytes);
            get_input(&s.document, "salt-input").set_value(&seed);
            s.change_world(&seed);
        }
        sync_ui(st);
        schedule_derive(st);
    });

    // Extra passphrase
    {
        let st = Rc::clone(state);
        let input = get_input(&document, "extra-pass");
        let cb = Closure::<dyn FnMut()>::new(move || schedule_derive(&st));
        let _ = input.add_event_listener_with_callback("input", cb.as_ref().unchecked_ref());
        cb.forget();
    }

    // Lock & Test button
    bind_click(&document, "btn-lock-test", state, |st| {
        let vault_opt = {
            let s = st.borrow();
            if s.stops.is_empty() {
                None
            } else {
                let extra = s.extra_passphrase();
                let secret = get_input(&s.document, "secret-input").value();
                derive_keys(
                    &s.world,
                    DeriveInfo {
                        route: &s.stops,
                        extra_passphrase: &extra,
                    },
                )
                .ok()
                .map(|derived| {
                    let key_bytes = hex::decode(&derived.memory_test_key_hex).unwrap_or_default();
                    let tag = hex::encode(Sha256::digest(&key_bytes));
                    let masked = xor_stream(&key_bytes, secret.as_bytes());
                    LockedVault {
                        stop_count: s.stops.len(),

                        key_tag_hex: tag,
                        masked_secret: masked,
                    }
                })
            }
        };

        if let Some(vault) = vault_opt {
            let count = vault.stop_count;
            {
                let mut s = st.borrow_mut();
                s.locked_vault = Some(vault);
                s.test_stops.clear();
                s.mode = AppMode::Test;
                s.enter(1);
                s.r_idx = None;
                s.d_idx = None;
                s.b_idx = None;
                let status = get_el(&s.document, "test-status");
                status.set_class_name("banner-note warn");
                status.set_inner_html(&format!(
                    "Treasure locked with <strong>{count} stop(s)</strong> ({} bits). Navigate back from memory and click <strong>Dig Here</strong>.",
                    count * BITS_PER_STOP
                ));
            }
            sync_ui(st);
            schedule_derive(st);
        }
    });

    // Dig Here button
    bind_click(&document, "btn-dig", state, |st| {
        let s = st.borrow();
        let Some(vault) = &s.locked_vault else { return };
        if s.test_stops.is_empty() {
            return;
        }
        let extra = s.extra_passphrase();
        let status = get_el(&s.document, "test-status");
        if let Ok(derived) = derive_keys(
            &s.world,
            DeriveInfo {
                route: &s.test_stops,
                extra_passphrase: &extra,
            },
        ) {
            let key_bytes = hex::decode(&derived.memory_test_key_hex).unwrap_or_default();
            let tag = hex::encode(Sha256::digest(&key_bytes));
            if tag == vault.key_tag_hex {
                let recovered_bytes = xor_stream(&key_bytes, &vault.masked_secret);
                let recovered = String::from_utf8_lossy(&recovered_bytes);
                status.set_class_name("banner-note ok");
                status.set_inner_html(&format!(
                    "<strong>Treasure unearthed!</strong><br/>Recovered note: <code>{}</code>",
                    escape_html(&recovered)
                ));
            } else {
                status.set_class_name("banner-note warn");
                status.set_inner_html(&format!(
                    "<strong>Different valid passphrase derived:</strong> <code>{}</code>.<br/>The test lock did not open here—demonstrating plausible deniability.",
                    escape_html(&derived.bip39_passphrase)
                ));
            }
        }
    });

    // Clear test attempt
    bind_click(&document, "btn-clear-test", state, |st| {
        {
            let mut s = st.borrow_mut();
            s.test_stops.clear();
            s.enter(1);
            s.r_idx = None;
            s.d_idx = None;
            s.b_idx = None;
        }
        sync_ui(st);
        schedule_derive(st);
    });

    // Copy buttons
    for (btn_id, target_id) in [("copy-words", "words-out"), ("copy-hex", "hex-out")] {
        let doc = document.clone();
        let win = window.clone();
        let btn = get_el(&doc, btn_id);
        let cb = Closure::<dyn FnMut()>::new(move || {
            if let Some(txt) = get_el(&doc, target_id).text_content() {
                let _ = win.navigator().clipboard().write_text(&txt);
                let b = get_el(&doc, btn_id);
                b.set_text_content(Some("Copied!"));
                let b2 = b.clone();
                let reset = Closure::<dyn FnMut()>::new(move || b2.set_text_content(Some("Copy")));
                let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
                    reset.as_ref().unchecked_ref(),
                    1000,
                );
                reset.forget();
            }
        });
        let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
        cb.forget();
    }
}

fn wire_pointer_events(state: &Rc<RefCell<AppState>>, canvas: &HtmlCanvasElement) {
    bind_pointer(canvas, "pointerdown", state, |s, event| {
        let mut s = s.borrow_mut();
        if !event.is_primary() || event.button() != 0 || s.gesture.is_some() {
            return;
        }
        let start = s.pointer_position(event);
        let id = event.pointer_id();
        let _ = s.canvas.set_pointer_capture(id);
        s.gesture = Some(Gesture {
            id,
            start,
            last: start,
            dragging: false,
        });
    });
    bind_pointer(canvas, "pointermove", state, |state, event| {
        let mut s = state.borrow_mut();
        let point = s.pointer_position(event);
        if s.gesture.is_some() {
            if s.drag(event.pointer_id(), point) {
                drop(s);
                request_draw(state);
            }
        } else if event.pointer_type() != "touch" {
            s.hover(point);
        }
    });
    bind_pointer(canvas, "pointerup", state, |state, event| {
        let changed_route = {
            let mut s = state.borrow_mut();
            if s.gesture
                .as_ref()
                .is_none_or(|gesture| gesture.id != event.pointer_id())
            {
                return;
            }
            let point = s.pointer_position(event);
            let dragged = s.drag(event.pointer_id(), point);
            s.gesture = None;
            let _ = s.canvas.class_list().remove_1("dragging");
            let _ = s.canvas.release_pointer_capture(event.pointer_id());
            if dragged {
                drop(s);
                request_draw(state);
                return;
            }
            if !(0.0..s.frame.width).contains(&point[0])
                || !(0.0..s.frame.height).contains(&point[1])
            {
                return;
            }
            let Some(index) = s.renderer.hit_test(point) else {
                return;
            };
            s.select(index)
        };
        sync_ui(state);
        if changed_route {
            schedule_derive(state);
        }
    });
    for name in ["pointercancel", "lostpointercapture"] {
        bind_pointer(canvas, name, state, |state, event| {
            let mut s = state.borrow_mut();
            if s.gesture
                .as_ref()
                .is_some_and(|gesture| gesture.id == event.pointer_id())
            {
                s.gesture = None;
                s.hover_idx = None;
                let _ = s.canvas.class_list().remove_1("dragging");
                s.draw();
            }
        });
    }
    bind_pointer(canvas, "pointerleave", state, |state, _| {
        let mut s = state.borrow_mut();
        if s.hover_idx.take().is_some() && s.gesture.is_none() {
            s.draw();
        }
    });
}

fn bind_pointer(
    canvas: &HtmlCanvasElement,
    name: &str,
    state: &Rc<RefCell<AppState>>,
    mut handle: impl FnMut(&Rc<RefCell<AppState>>, &PointerEvent) + 'static,
) {
    let state = Rc::clone(state);
    let callback = Closure::<dyn FnMut(PointerEvent)>::new(move |event| handle(&state, &event));
    let _ = canvas.add_event_listener_with_callback(name, callback.as_ref().unchecked_ref());
    callback.forget();
}

fn request_draw(state: &Rc<RefCell<AppState>>) {
    let window = {
        let mut s = state.borrow_mut();
        if std::mem::replace(&mut s.draw_pending, true) {
            return;
        }
        s.window.clone()
    };
    let state = Rc::clone(state);
    let repaint = Closure::once_into_js(move || {
        let mut s = state.borrow_mut();
        s.draw_pending = false;
        s.draw();
    });
    if window
        .request_animation_frame(repaint.unchecked_ref())
        .is_err()
    {
        let _ = repaint
            .unchecked_ref::<js_sys::Function>()
            .call0(&wasm_bindgen::JsValue::NULL);
    }
}

fn schedule_derive(state: &Rc<RefCell<AppState>>) {
    let (window, seq) = {
        let mut s = state.borrow_mut();
        s.derive_seq = s.derive_seq.wrapping_add(1);
        let stops = s.active_stops();
        if stops.is_empty() {
            get_el(&s.document, "words-out").set_text_content(Some("—"));
            get_el(&s.document, "hex-out").set_text_content(Some("—"));
            get_el(&s.document, "kdf-badge").set_text_content(Some("Argon2id"));
            return;
        }
        get_el(&s.document, "words-out").set_text_content(Some("—"));
        get_el(&s.document, "hex-out").set_text_content(Some("—"));
        get_el(&s.document, "kdf-badge").set_text_content(Some("Deriving…"));
        (s.window.clone(), s.derive_seq)
    };

    let st = Rc::clone(state);
    let cb = Closure::once_into_js(move || {
        let s = st.borrow();
        if s.derive_seq != seq {
            return;
        }
        let stops = s.active_stops();
        if stops.is_empty() {
            return;
        }
        let extra = s.extra_passphrase();
        let t0 = s.window.performance().map(|p| p.now()).unwrap_or(0.0);
        match derive_keys(
            &s.world,
            DeriveInfo {
                route: stops,
                extra_passphrase: &extra,
            },
        ) {
            Ok(derived) => {
                let dt =
                    (s.window.performance().map(|p| p.now()).unwrap_or(0.0) - t0).round() as u32;
                get_el(&s.document, "words-out").set_text_content(Some(&derived.bip39_passphrase));
                get_el(&s.document, "hex-out").set_text_content(Some(&derived.raw_entropy_hex));
                get_el(&s.document, "kdf-badge")
                    .set_text_content(Some(&format!("Argon2id · {dt} ms")));
            }
            Err(err) => {
                get_el(&s.document, "kdf-badge").set_text_content(Some("KDF Error"));
                get_el(&s.document, "hex-out").set_text_content(Some(&err.to_string()));
            }
        }
    });
    let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 18);
}

fn sync_ui(state: &Rc<RefCell<AppState>>) {
    let (doc, level, biome, show_labels, mode, stops, locked) = {
        let s = state.borrow();
        (
            s.document.clone(),
            s.level,
            s.r_idx
                .and_then(|r| s.world.land(r).ok())
                .map(|land| land.biome),
            s.show_labels,
            s.mode,
            s.active_stops().to_vec(),
            s.locked_vault.is_some(),
        )
    };

    // Breadcrumbs & HUD
    let bc = get_el(&doc, "breadcrumbs");
    bc.set_inner_html("");
    let add_crumb = |label: &str, target_lvl: u8| {
        if bc.child_element_count() > 0
            && let Ok(sep) = doc.create_element("span")
        {
            sep.set_class_name("crumb-sep");
            sep.set_text_content(Some("›"));
            let _ = bc.append_child(&sep);
        }
        if let Ok(btn) = doc.create_element("button") {
            btn.set_class_name(if level == target_lvl {
                "crumb current"
            } else {
                "crumb"
            });
            btn.set_text_content(Some(label));
            let st = Rc::clone(state);
            let cb = Closure::<dyn FnMut()>::new(move || {
                {
                    let mut s = st.borrow_mut();
                    s.enter(target_lvl);
                }
                sync_ui(&st);
            });
            let _ = btn.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
            cb.forget();
            let _ = bc.append_child(&btn);
        }
    };

    let levels = ["Globe", "Region", "District", "Scene"];
    for target in 1..=level {
        add_crumb(levels[usize::from(target - 1)], target);
    }
    let instruction = match level {
        1 => "Drag to spin · Select a land to descend",
        2 => "Drag to explore · Select a landmark to enter a district",
        3 => "Drag to explore · Select a zone to enter a scene",
        _ if mode == AppMode::Bury => "Drag to explore · Select a landmark to add or remove a stop",
        _ => "Drag to explore · Select your landmarks in the order you remember",
    };
    get_el(&doc, "hud-step").set_text_content(Some(instruction));
    get_el(&doc, "hud-biome").set_text_content(biome.filter(|_| level > 1).map(|id| id.as_str()));

    get_button(&doc, "btn-back").set_disabled(level == 1);
    let toggle = get_el(&doc, "btn-labels");
    let _ = toggle
        .class_list()
        .toggle_with_force("active-toggle", show_labels);
    let _ = toggle.set_attribute("aria-pressed", if show_labels { "true" } else { "false" });

    // Stops list
    let list_el = get_el(&doc, "stops-list");
    list_el.set_inner_html("");
    if stops.is_empty() {
        let msg = if mode == AppMode::Bury {
            "Explore any biome down to <strong>Level 4</strong> and click a landmark to bury your first stop."
        } else {
            "Navigate back from memory and click the exact anchor(s) where you buried your treasure."
        };
        list_el.set_inner_html(&format!("<div class='empty-state'>{msg}</div>"));
    } else {
        for (i, stop) in stops.iter().enumerate() {
            if let Ok(row) = doc.create_element("div") {
                row.set_class_name("stop-item");
                row.set_inner_html(&format!(
                    "<div class='stop-main'><span class='stop-title'>Stop {}</span></div><div class='stop-btns'></div>",
                    i + 1,
                ));
                if let Ok(Some(btns)) = row.query_selector(".stop-btns") {
                    // View button
                    if let Ok(view_btn) = doc.create_element("button") {
                        view_btn.set_class_name("tiny-btn");
                        view_btn.set_text_content(Some("View"));
                        let st = Rc::clone(state);
                        let target_stop = *stop;
                        let cb = Closure::<dyn FnMut()>::new(move || {
                            {
                                let mut s = st.borrow_mut();
                                s.r_idx = Some(target_stop.r_idx);
                                s.d_idx = Some(target_stop.d_idx);
                                s.b_idx = Some(target_stop.b_idx);
                                s.enter(4);
                            }
                            sync_ui(&st);
                        });
                        let _ = view_btn
                            .add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
                        cb.forget();
                        let _ = btns.append_child(&view_btn);
                    }
                    // Delete button
                    if let Ok(del_btn) = doc.create_element("button") {
                        del_btn.set_class_name("tiny-btn");
                        del_btn.set_text_content(Some("✕"));
                        let st = Rc::clone(state);
                        let cb = Closure::<dyn FnMut()>::new(move || {
                            {
                                let mut s = st.borrow_mut();
                                let list = s.active_stops_mut();
                                if i < list.len() {
                                    list.remove(i);
                                }
                            }
                            sync_ui(&st);
                            schedule_derive(&st);
                        });
                        let _ = del_btn
                            .add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
                        cb.forget();
                        let _ = btns.append_child(&del_btn);
                    }
                }
                let _ = list_el.append_child(&row);
            }
        }
    }

    // Entropy meter
    let total_bits = stops.len() * BITS_PER_STOP;
    get_el(&doc, "bits-badge").set_text_content(Some(&format!("{total_bits} bits")));
    let pct = ((total_bits as f64 / (4 * BITS_PER_STOP) as f64) * 100.0).min(100.0);
    if let Ok(fill) = get_el(&doc, "entropy-fill").dyn_into::<HtmlElement>() {
        let _ = fill.style().set_property("width", &format!("{pct:.1}%"));
    }
    let combos = if stops.is_empty() {
        "0 combinations".to_owned()
    } else if total_bits <= 2 * BITS_PER_STOP {
        format!("{} combinations", 1_u64 << total_bits)
    } else {
        format!("~2^{total_bits} combinations")
    };
    get_el(&doc, "combos-label").set_text_content(Some(&combos));

    // Mode tabs & panels
    let _ = get_el(&doc, "tab-bury")
        .class_list()
        .toggle_with_force("active", mode == AppMode::Bury);
    let _ = get_el(&doc, "tab-test")
        .class_list()
        .toggle_with_force("active", mode == AppMode::Test);
    if let Ok(bury) = get_el(&doc, "bury-box").dyn_into::<HtmlElement>() {
        let _ = bury.style().set_property(
            "display",
            if mode == AppMode::Bury {
                "block"
            } else {
                "none"
            },
        );
    }
    if let Ok(test) = get_el(&doc, "test-box").dyn_into::<HtmlElement>() {
        let _ = test.style().set_property(
            "display",
            if mode == AppMode::Test {
                "block"
            } else {
                "none"
            },
        );
    }
    get_el(&doc, "route-title").set_text_content(Some(if mode == AppMode::Bury {
        "Treasure Route (Anchors)"
    } else {
        "Memory Recovery Attempt"
    }));
    get_button(&doc, "btn-lock-test").set_disabled(state.borrow().stops.is_empty());
    get_button(&doc, "btn-dig").set_disabled(state.borrow().test_stops.is_empty() || !locked);

    state.borrow_mut().draw();
}

fn xor_stream(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut block_idx: u32 = 0;
    let mut pos = 0;
    while pos < data.len() {
        let mut h = Sha256::new();
        h.update(key);
        h.update(block_idx.to_le_bytes());
        let mask = h.finalize();
        for &m in &mask {
            if pos >= data.len() {
                break;
            }
            out.push(data[pos] ^ m);
            pos += 1;
        }
        block_idx += 1;
    }
    out
}

fn bind_click<F>(doc: &Document, id: &str, state: &Rc<RefCell<AppState>>, mut f: F)
where
    F: FnMut(&Rc<RefCell<AppState>>) + 'static,
{
    let st = Rc::clone(state);
    let el = get_el(doc, id);
    let cb = Closure::<dyn FnMut()>::new(move || f(&st));
    let _ = el.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref());
    cb.forget();
}

fn get_el(doc: &Document, id: &str) -> Element {
    doc.get_element_by_id(id)
        .unwrap_or_else(|| panic!("expected element #{id} in index.html; qed"))
}

fn get_input(doc: &Document, id: &str) -> HtmlInputElement {
    get_el(doc, id)
        .dyn_into()
        .unwrap_or_else(|_| panic!("expected #{id} to be an <input>; qed"))
}

fn get_button(doc: &Document, id: &str) -> HtmlButtonElement {
    get_el(doc, id)
        .dyn_into()
        .unwrap_or_else(|_| panic!("expected #{id} to be a <button>; qed"))
}

fn escape_html(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
