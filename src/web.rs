//! Browser glue for the web build: downloads, local storage, and the browser's versions of the
//! Windows-only modules (driver, win), so the shared UI code needs few platform checks.

use wasm_bindgen::JsCast;

/// Starts a download of `bytes` named `name`.
pub fn download(name: &str, bytes: &[u8]) {
    let run = || -> Option<()> {
        let doc = web_sys::window()?.document()?;
        let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
        let opts = web_sys::BlobPropertyBag::new();
        opts.set_type("application/octet-stream");
        let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &opts).ok()?;
        let url = web_sys::Url::create_object_url_with_blob(&blob).ok()?;
        let a: web_sys::HtmlAnchorElement = doc.create_element("a").ok()?.dyn_into().ok()?;
        a.set_href(&url);
        a.set_download(name);
        a.click();
        // The browser has taken its own reference by now.
        let _ = web_sys::Url::revoke_object_url(&url);
        Some(())
    };
    let _ = run();
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

pub fn load(key: &str) -> Option<String> {
    storage()?.get_item(key).ok()?
}

pub fn store(key: &str, value: &str) {
    if let Some(s) = storage() {
        let _ = s.set_item(key, value);
    }
}

/// Chrome and Edge have WebUSB; Firefox and Safari don't.
pub fn has_webusb() -> bool {
    web_sys::window().is_some_and(|w| !js_sys::Reflect::get(&w.navigator(), &"usb".into()).map_or(true, |v| v.is_undefined()))
}

pub mod driver {
    //! A browser can't see or change Windows drivers; it only lists devices it can already open.
    #[derive(Clone, Debug, PartialEq)]
    pub struct Port {
        pub instance_id: String,
        pub name: String,
        pub service: String,
        pub problem: u32,
    }

    impl Port {
        pub fn is_winusb(&self) -> bool {
            true
        }
    }

    pub fn ti_ports() -> Vec<Port> {
        Vec::new()
    }

    pub fn bind_elevated(_instance_id: &str) -> Result<(), String> {
        Err("Drivers can only be set up from the RustyTI desktop app".into())
    }
}

pub mod win {
    pub fn open(target: &str) {
        if let Some(w) = web_sys::window() {
            let _ = w.open_with_url_and_target(target, "_blank");
        }
    }

    pub fn animations_on() -> bool {
        !web_sys::window().and_then(|w| w.match_media("(prefers-reduced-motion: reduce)").ok().flatten()).is_some_and(|m| m.matches())
    }
}
