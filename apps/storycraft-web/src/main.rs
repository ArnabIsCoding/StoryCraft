//! StoryCraft in the browser. Build with `cargo xtask web` (needs the `wasm32-unknown-unknown`
//! target and `wasm-bindgen-cli`); it writes `apps/storycraft-web/dist/`, which any static
//! server can host. File › Open uses the browser's file picker; Save and the exports download
//! the file. Fonts, the word list and the sample script are compiled in, so it works offline.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("storycraft-web runs in the browser: build it with `cargo xtask web` (target wasm32-unknown-unknown).");
}

#[cfg(target_arch = "wasm32")]
mod web {
    use scriptcraft_engine::Session;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use scriptcraft_ui_egui::speech::{SpeechHost, Voice};
    use scriptcraft_ui_egui::{FileHost, Inbox, ScriptApp};
    use wasm_bindgen::JsCast;
    use wasm_bindgen::JsValue;
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::prelude::wasm_bindgen;

    #[wasm_bindgen(inline_js = "
let opening;
export function darkTheme() {
    try { return localStorage.getItem('storycraft.theme') !== 'light'; }
    catch { return true; }
}
export function saveTheme(dark) {
    try { localStorage.setItem('storycraft.theme', dark ? 'dark' : 'light'); }
    catch { /* The theme still applies to this tab. */ }
}
function projectDb() {
    return opening ??= new Promise((resolve, reject) => {
        const request = indexedDB.open('storycraft', 2);
        request.onupgradeneeded = () => {
            const db = request.result;
            if (!db.objectStoreNames.contains('projects')) db.createObjectStore('projects');
            db.createObjectStore('media');
        };
        request.onsuccess = () => resolve(request.result);
        request.onerror = () => reject(request.error);
        request.onblocked = () => reject(new Error('StoryCraft storage is open in another tab'));
    });
}
export async function loadRecovery() {
    const db = await projectDb();
    return new Promise((resolve, reject) => {
        const tx = db.transaction(['projects', 'media']);
        const projects = tx.objectStore('projects');
        const head = projects.get('checkpoint');
        const project = projects.get('localProject');
        const legacy = projects.get('recovery');
        const data = tx.objectStore('media').getAll();
        const keys = tx.objectStore('media').getAllKeys();
        tx.oncomplete = () => resolve(head.result
            ? [head.result, keys.result.map((k, i) => [k, data.result[i]]), project.result]
            : legacy.result);
        tx.onabort = () => reject(tx.error);
    });
}
export async function loadForms() {
    const db = await projectDb();
    return new Promise((resolve, reject) => {
        const request = db.transaction('projects').objectStore('projects').get('form-drafts');
        request.onsuccess = () => resolve(request.result);
        request.onerror = () => reject(request.error);
    });
}
export async function saveForms(bytes) {
    const db = await projectDb();
    return new Promise((resolve, reject) => {
        const tx = db.transaction('projects','readwrite');
        tx.objectStore('projects').put(bytes,'form-drafts');
        tx.oncomplete = () => resolve();
        tx.onabort = () => reject(tx.error);
    });
}
export async function saveRecovery(metadata, ids, changed, project) {
    const db = await projectDb();
    return new Promise((resolve, reject) => {
        const tx = db.transaction(['projects', 'media'], 'readwrite');
        const projects = tx.objectStore('projects');
        const media = tx.objectStore('media');
        const incoming = new Map(changed);
        const expected = new Set(ids);
        for (const id of expected) {
            const exists = media.getKey(id);
            exists.onsuccess = () => {
                if (exists.result !== undefined) return;
                if (!incoming.has(id)) { tx.abort(); return; }
                media.put(incoming.get(id), id);
            };
        }
        const keys = media.getAllKeys();
        keys.onsuccess = () => {
            for (const key of keys.result) if (!expected.has(key)) media.delete(key);
        };
        projects.put(metadata, 'checkpoint');
        projects.put(project, 'localProject');
        projects.delete('recovery');
        tx.oncomplete = () => resolve();
        tx.onabort = () => reject(tx.error || new Error('Checkpoint changed in another tab'));
    });
}
let currentRecorder;
async function voiceNoteWav(blob) {
    const context = new AudioContext({sampleRate: 24000});
    try {
        const audio = await context.decodeAudioData(await blob.arrayBuffer());
        const frames = audio.getChannelData(0);
        const bytes = new Uint8Array(44 + frames.length * 2);
        const view = new DataView(bytes.buffer);
        const tag = new TextEncoder();
        bytes.set(tag.encode('RIFF'), 0);
        view.setUint32(4, bytes.length - 8, true);
        bytes.set(tag.encode('WAVEfmt '), 8);
        view.setUint32(16, 16, true);
        view.setUint16(20, 1, true);
        view.setUint16(22, 1, true);
        view.setUint32(24, audio.sampleRate, true);
        view.setUint32(28, audio.sampleRate * 2, true);
        view.setUint16(32, 2, true);
        view.setUint16(34, 16, true);
        bytes.set(tag.encode('data'), 36);
        view.setUint32(40, frames.length * 2, true);
        for (let i = 0; i < frames.length; i++) {
            view.setInt16(44 + i * 2, Math.max(-1, Math.min(1, frames[i])) * 32767, true);
        }
        return {name: 'Voice note.wav', data: bytes};
    } finally {
        await context.close();
    }
}
export async function startVoiceNote() {
    const stream = await navigator.mediaDevices.getUserMedia({audio: {channelCount: 1}});
    try {
        return await new Promise((resolve, reject) => {
            const recorder = new MediaRecorder(stream);
            currentRecorder = recorder;
            const chunks = [];
            let bytes = 0;
            const timer = setTimeout(() => stopVoiceNote(), 120000);
            recorder.ondataavailable = event => {
                bytes += event.data.size;
                if (bytes <= 32000000) chunks.push(event.data);
                else { reject(new Error('Voice note exceeds the project media limit')); stopVoiceNote(); }
            };
            recorder.onerror = event => {
                clearTimeout(timer);
                currentRecorder = undefined;
                reject(event.error);
            };
            recorder.onstop = () => {
                clearTimeout(timer);
                currentRecorder = undefined;
                stream.getTracks().forEach(track => track.stop());
                if (bytes <= 32000000) voiceNoteWav(new Blob(chunks, {type: recorder.mimeType})).then(resolve, reject);
            };
            recorder.start(250);
        });
    } finally {
        stream.getTracks().forEach(track => track.stop());
    }
}
export function stopVoiceNote() {
    if (currentRecorder?.state === 'recording') currentRecorder.stop();
}
")]
    extern "C" {
        #[wasm_bindgen(js_name = darkTheme)]
        fn dark_theme() -> bool;
        #[wasm_bindgen(js_name = saveTheme)]
        fn save_theme(dark: bool);
        #[wasm_bindgen(js_name = loadRecovery)]
        fn load_recovery() -> js_sys::Promise;
        #[wasm_bindgen(js_name = saveRecovery)]
        fn save_recovery(metadata: js_sys::Uint8Array, ids: js_sys::Array, changed: js_sys::Array, project: String) -> js_sys::Promise;
        #[wasm_bindgen(js_name = loadForms)]
        fn load_forms() -> js_sys::Promise;
        #[wasm_bindgen(js_name = saveForms)]
        fn save_forms(data: js_sys::Uint8Array) -> js_sys::Promise;
        #[wasm_bindgen(js_name = startVoiceNote)]
        fn start_voice_note() -> js_sys::Promise;
        #[wasm_bindgen(js_name = stopVoiceNote)]
        fn stop_voice_note();
    }

    /// Browser files: the file picker opens, a download saves.
    struct BrowserFiles {
        ctx: egui::Context,
    }

    #[derive(Default)]
    struct BrowserAudio {
        playing: Vec<(web_sys::HtmlAudioElement, String)>,
        recording: Rc<std::cell::Cell<bool>>,
    }

    impl scriptcraft_ui_egui::AudioHost for BrowserAudio {
        fn play(&mut self, mime: &str, bytes: &[u8], volume: f32, offset_seconds: f64) -> Result<(), String> {
            let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
            let opts = web_sys::BlobPropertyBag::new();
            opts.set_type(mime);
            let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &opts).map_err(|e| format!("{e:?}"))?;
            let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(|e| format!("{e:?}"))?;
            let playback = web_sys::HtmlAudioElement::new_with_src(&url).and_then(|audio| {
                audio.set_volume(f64::from(volume));
                if offset_seconds > 0.0 {
                    audio.set_current_time(offset_seconds);
                }
                audio.play().map(|promise| (audio, promise))
            });
            let (audio, promise) = playback.map_err(|error| {
                let _ = web_sys::Url::revoke_object_url(&url);
                format!("{error:?}")
            })?;
            wasm_bindgen_futures::spawn_local(async move {
                if let Err(error) = wasm_bindgen_futures::JsFuture::from(promise).await {
                    log::warn!("Audio playback blocked: {error:?}");
                }
            });
            self.playing.push((audio, url));
            Ok(())
        }

        fn stop(&mut self) {
            for (audio, url) in self.playing.drain(..) {
                let _ = audio.pause();
                let _ = web_sys::Url::revoke_object_url(&url);
            }
        }

        fn recording(&self) -> bool {
            self.recording.get()
        }

        fn record(&mut self, inbox: Inbox, ctx: egui::Context) -> Result<(), String> {
            if self.recording.get() {
                stop_voice_note();
                return Ok(());
            }
            let recording = self.recording.clone();
            recording.set(true);
            wasm_bindgen_futures::spawn_local(async move {
                let entry = match wasm_bindgen_futures::JsFuture::from(start_voice_note()).await {
                    Ok(note) => {
                        let name = js_sys::Reflect::get(&note, &JsValue::from_str("name")).ok().and_then(|name| name.as_string()).unwrap_or_default();
                        let data = js_sys::Reflect::get(&note, &JsValue::from_str("data"))
                            .ok()
                            .map(|data| js_sys::Uint8Array::from(data).to_vec())
                            .unwrap_or_default();
                        (name, data)
                    }
                    Err(error) => {
                        log::warn!("Voice note could not record: {error:?}");
                        ("Voice note failed".into(), Vec::new())
                    }
                };
                recording.set(false);
                if let Ok(mut queue) = inbox.lock() {
                    queue.push(entry);
                }
                ctx.request_repaint();
            });
            Ok(())
        }
    }

    impl FileHost for BrowserFiles {
        fn open(&self, inbox: Inbox) {
            let ctx = self.ctx.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let picked = rfd::AsyncFileDialog::new().add_filter("Script", &scriptcraft_engine::io::OPEN_EXTENSIONS).pick_file().await;
                if let Some(f) = picked {
                    let bytes = f.read().await;
                    if let Ok(mut q) = inbox.lock() {
                        q.push((f.file_name(), bytes));
                    }
                    ctx.request_repaint();
                }
            });
        }

        fn open_story_artifact(&self, inbox: Inbox, extension: &'static str) {
            let ctx = self.ctx.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let picked = rfd::AsyncFileDialog::new().add_filter("StoryCraft import", &[extension]).pick_file().await;
                let entry = if let Some(file) = picked { (file.file_name(), file.read().await) } else { (String::new(), Vec::new()) };
                if let Ok(mut queue) = inbox.lock() {
                    queue.push(entry);
                }
                ctx.request_repaint();
            });
        }

        fn open_media(&self, inbox: Inbox) {
            let ctx = self.ctx.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let picked =
                    rfd::AsyncFileDialog::new().add_filter("Media", &["png", "jpg", "jpeg", "wav", "mp3", "ogg", "webm", "m4a"]).pick_file().await;
                let entry = if let Some(file) = picked { (file.file_name(), file.read().await) } else { (String::new(), Vec::new()) };
                if let Ok(mut queue) = inbox.lock() {
                    queue.push(entry);
                }
                ctx.request_repaint();
            });
        }

        fn save(&self, name: &str, bytes: Vec<u8>) -> Result<(), String> {
            download(name, &bytes).map_err(|error| format!("Download failed: {error:?}"))
        }
    }

    /// Offer `bytes` as a download named `name`.
    fn download(name: &str, bytes: &[u8]) -> Result<(), wasm_bindgen::JsValue> {
        let window = web_sys::window().ok_or("no window")?;
        let document = window.document().ok_or("no document")?;
        let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
        let opts = web_sys::BlobPropertyBag::new();
        opts.set_type("application/octet-stream");
        let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &opts)?;
        let url = web_sys::Url::create_object_url_with_blob(&blob)?;
        let a: web_sys::HtmlAnchorElement = document.create_element("a")?.dyn_into()?;
        a.set_href(&url);
        a.set_download(name);
        a.click();
        web_sys::Url::revoke_object_url(&url)?;
        Ok(())
    }

    /// Printing in the browser: the PDF loads in a hidden frame and the browser's own print window
    /// opens on it, where the printer and copies are chosen. If the frame can't print (some
    /// browsers block printing PDFs in frames), the PDF opens in a new tab instead.
    struct BrowserPrint {
        done: Rc<RefCell<Vec<Result<String, String>>>>,
        /// The frame and object URL of the last job, removed when the next one starts.
        last: Option<(web_sys::HtmlIFrameElement, String)>,
        _onload: Option<Closure<dyn FnMut()>>,
    }

    impl BrowserPrint {
        fn new() -> Self {
            BrowserPrint { done: Rc::default(), last: None, _onload: None }
        }

        fn clear(&mut self) {
            if let Some((frame, url)) = self.last.take() {
                frame.remove();
                let _ = web_sys::Url::revoke_object_url(&url);
            }
            self._onload = None;
        }
    }

    impl scriptcraft_ui_egui::printing::PrintHost for BrowserPrint {
        fn engine(&self) -> String {
            "browser print window".into()
        }
        fn printers(&mut self, _refresh: bool) -> Result<Vec<scriptcraft_ui_egui::printing::Printer>, String> {
            Ok(Vec::new())
        }
        fn chooses_in_dialog(&self) -> bool {
            true
        }
        fn send(&mut self, job: scriptcraft_ui_egui::printing::PrintJob) -> Result<(), String> {
            self.clear();
            let fail = |_: JsValue| String::from("the browser could not prepare the pages");
            let window = web_sys::window().ok_or("no window")?;
            let document = window.document().ok_or("no document")?;
            let body = document.body().ok_or("no page body")?;
            let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(job.pdf.as_slice()));
            let opts = web_sys::BlobPropertyBag::new();
            opts.set_type("application/pdf");
            let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &opts).map_err(fail)?;
            let url = web_sys::Url::create_object_url_with_blob(&blob).map_err(fail)?;
            let frame: web_sys::HtmlIFrameElement =
                document.create_element("iframe").map_err(fail)?.dyn_into().map_err(|_| String::from("no frame"))?;
            let _ = frame.set_attribute("style", "position:fixed;right:0;bottom:0;width:0;height:0;border:0;visibility:hidden");
            let _ = frame.set_attribute("aria-hidden", "true");
            let done = self.done.clone();
            let (f2, u2, name, pages) = (frame.clone(), url.clone(), job.name.clone(), job.pages);
            let onload = Closure::<dyn FnMut()>::new(move || {
                let printed = f2.content_window().map(|w| w.focus().and_then(|()| w.print()));
                let msg = match printed {
                    Some(Ok(())) => Ok(format!("Opened the print window for {name} ({pages} pages)")),
                    _ => match web_sys::window().map(|w| w.open_with_url_and_target(&u2, "_blank")) {
                        Some(Ok(_)) => Ok(format!("Opened {name} in a new tab; print it from there")),
                        _ => Err("the browser blocked printing; use Download PDF".to_string()),
                    },
                };
                done.borrow_mut().push(msg);
            });
            frame.set_onload(Some(onload.as_ref().unchecked_ref()));
            frame.set_src(&url);
            body.append_child(&frame).map_err(fail)?;
            self._onload = Some(onload);
            self.last = Some((frame, url));
            Ok(())
        }
        fn finished(&mut self) -> Vec<Result<String, String>> {
            std::mem::take(&mut *self.done.borrow_mut())
        }
        fn cleanup(&mut self) {
            self.clear();
        }
    }

    /// Speech in the browser: speech synthesis reads aloud; speech recognition (where the browser
    /// has it, e.g. Chrome, Edge and Safari) dictates. The browser decides which voices exist and
    /// whether recognition runs on the device or a service of the browser's vendor.
    struct BrowserSpeech {
        ctx: egui::Context,
        heard: Rc<RefCell<Vec<Result<String, String>>>>,
        listening: Rc<Cell<bool>>,
        recognition: Option<JsValue>,
        _callbacks: Vec<Closure<dyn FnMut(JsValue)>>,
    }

    fn synth() -> Option<web_sys::SpeechSynthesis> {
        web_sys::window().and_then(|w| w.speech_synthesis().ok())
    }

    /// The browser's speech recognition constructor, if it has one.
    fn recognition_ctor() -> Option<js_sys::Function> {
        let w = web_sys::window()?;
        ["SpeechRecognition", "webkitSpeechRecognition"]
            .iter()
            .find_map(|k| js_sys::Reflect::get(&w, &JsValue::from_str(k)).ok().and_then(|f| f.dyn_into::<js_sys::Function>().ok()))
    }

    fn get(v: &JsValue, k: &str) -> JsValue {
        js_sys::Reflect::get(v, &JsValue::from_str(k)).unwrap_or(JsValue::UNDEFINED)
    }

    impl BrowserSpeech {
        fn new(ctx: egui::Context) -> Self {
            BrowserSpeech { ctx, heard: Rc::default(), listening: Rc::default(), recognition: None, _callbacks: Vec::new() }
        }

        fn recognizer(&mut self) -> Result<JsValue, String> {
            if let Some(r) = &self.recognition {
                return Ok(r.clone());
            }
            let ctor = recognition_ctor().ok_or("this browser has no speech recognition")?;
            let r = js_sys::Reflect::construct(&ctor, &js_sys::Array::new()).map_err(|_| "speech recognition could not start")?;
            let set = |k: &str, v: &JsValue| {
                let _ = js_sys::Reflect::set(&r, &JsValue::from_str(k), v);
            };
            set("continuous", &JsValue::TRUE);
            set("interimResults", &JsValue::FALSE);
            if let Some(lang) = web_sys::window().and_then(|w| w.navigator().language()) {
                set("lang", &JsValue::from_str(&lang));
            }
            let (heard, ctx) = (self.heard.clone(), self.ctx.clone());
            let on_result = Closure::<dyn FnMut(JsValue)>::new(move |ev: JsValue| {
                let results = get(&ev, "results");
                let from = get(&ev, "resultIndex").as_f64().unwrap_or(0.0) as u32;
                let n = get(&results, "length").as_f64().unwrap_or(0.0) as u32;
                for i in from..n {
                    let res = js_sys::Reflect::get(&results, &JsValue::from(i)).unwrap_or(JsValue::UNDEFINED);
                    if get(&res, "isFinal").as_bool() == Some(true)
                        && let Some(t) = get(&get(&res, "0"), "transcript").as_string()
                    {
                        heard.borrow_mut().push(Ok(t));
                    }
                }
                ctx.request_repaint();
            });
            let (heard, ctx) = (self.heard.clone(), self.ctx.clone());
            let on_error = Closure::<dyn FnMut(JsValue)>::new(move |ev: JsValue| {
                let e = get(&ev, "error").as_string().unwrap_or_else(|| "unknown".into());
                if e != "no-speech" && e != "aborted" {
                    heard.borrow_mut().push(Err(format!("Dictation stopped: {e}")));
                }
                ctx.request_repaint();
            });
            // Browsers stop listening after a silence; keep going until the user stops.
            let (listening, again) = (self.listening.clone(), r.clone());
            let on_end = Closure::<dyn FnMut(JsValue)>::new(move |_: JsValue| {
                if listening.get()
                    && let Ok(start) = get(&again, "start").dyn_into::<js_sys::Function>()
                {
                    let _ = start.call0(&again);
                }
            });
            set("onresult", on_result.as_ref());
            set("onerror", on_error.as_ref());
            set("onend", on_end.as_ref());
            self._callbacks = vec![on_result, on_error, on_end];
            self.recognition = Some(r.clone());
            Ok(r)
        }
    }

    impl SpeechHost for BrowserSpeech {
        fn engine(&self) -> String {
            "browser speech synthesis".into()
        }
        fn voices(&mut self) -> Vec<Voice> {
            synth()
                .map(|s| {
                    s.get_voices()
                        .iter()
                        .filter_map(|v| v.dyn_into::<web_sys::SpeechSynthesisVoice>().ok())
                        .map(|v| Voice { name: v.name(), lang: v.lang() })
                        .collect()
                })
                .unwrap_or_default()
        }
        fn speak(&mut self, text: &str, voice: Option<&str>, rate: u32) -> Result<(), String> {
            let s = synth().ok_or("this browser has no speech synthesis")?;
            s.cancel();
            let u = web_sys::SpeechSynthesisUtterance::new_with_text(text).map_err(|_| "could not prepare speech")?;
            if let Some(name) = voice
                && let Some(v) = s.get_voices().iter().filter_map(|v| v.dyn_into::<web_sys::SpeechSynthesisVoice>().ok()).find(|v| v.name() == name)
            {
                u.set_voice(Some(&v));
            }
            u.set_rate((rate as f32 / 180.0).clamp(0.3, 3.0));
            s.speak(&u);
            Ok(())
        }
        fn speaking(&mut self) -> bool {
            synth().is_some_and(|s| s.speaking() || s.pending())
        }
        fn stop(&mut self) {
            if let Some(s) = synth() {
                s.cancel();
            }
        }
        fn can_listen(&self) -> bool {
            recognition_ctor().is_some()
        }
        fn listen(&mut self, on: bool) -> Result<(), String> {
            let r = self.recognizer()?;
            self.listening.set(on);
            let f = get(&r, if on { "start" } else { "stop" }).dyn_into::<js_sys::Function>().map_err(|_| "speech recognition is not usable")?;
            f.call0(&r).map(|_| ()).map_err(|_| "the browser refused the microphone".to_string())
        }
        fn listening(&self) -> bool {
            self.listening.get()
        }
        fn heard(&mut self) -> Vec<Result<String, String>> {
            self.heard.borrow_mut().drain(..).collect()
        }
    }

    struct WebApp {
        app: ScriptApp,
        last_dark: bool,
        checkpoint: u64,
        form_pending: bool,
        form_result: Rc<std::cell::Cell<Option<bool>>>,
        media_saved: std::collections::BTreeSet<String>,
        save_pending: bool,
        save_result: Rc<std::cell::RefCell<Option<Result<(u64, std::collections::BTreeSet<String>), String>>>>,
        last_save: f64,
        save_error: Rc<std::cell::RefCell<Option<String>>>,
    }

    impl eframe::App for WebApp {
        fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
            self.app.logic(ctx);
            if let Some(ok) = self.form_result.take() {
                self.form_pending = false;
                self.app.form_store_failed(!ok);
            }
            if let Some(msg) = self.save_error.borrow_mut().take() {
                log::warn!("{msg}");
                self.app.session.status = msg;
            }
            if let Some(result) = self.save_result.borrow_mut().take() {
                self.save_pending = false;
                match result {
                    Ok((revision, media)) => {
                        self.checkpoint = revision;
                        self.app.browser_checkpoint = Some(revision);
                        self.media_saved = media;
                    }
                    Err(err) => {
                        self.media_saved.clear();
                        *self.save_error.borrow_mut() = Some(err);
                    }
                }
            }
            let now = ctx.input(|i| i.time);
            let revision = self.app.session.revision();
            if revision != self.checkpoint && !self.save_pending {
                if now - self.last_save >= 3.0 {
                    self.last_save = now;
                    let script = &self.app.session.script;
                    match scriptcraft_engine::project::checkpoint_metadata(script) {
                        Ok(metadata) => {
                            let media: std::collections::BTreeSet<_> = script.story.assets.keys().cloned().collect();
                            let ids = js_sys::Array::new();
                            let changed = js_sys::Array::new();
                            for (id, asset) in &script.story.assets {
                                ids.push(&JsValue::from_str(id));
                                if !self.media_saved.contains(id) {
                                    let pair = js_sys::Array::new();
                                    pair.push(&JsValue::from_str(id));
                                    pair.push(&js_sys::Uint8Array::from(asset.bytes.as_slice()));
                                    changed.push(&pair);
                                }
                            }
                            self.save_pending = true;
                            let project = self.app.local_project_key().to_owned();
                            let completed = self.save_result.clone();
                            let wake = ctx.clone();
                            wasm_bindgen_futures::spawn_local(async move {
                                let result = wasm_bindgen_futures::JsFuture::from(save_recovery(
                                    js_sys::Uint8Array::from(metadata.as_slice()),
                                    ids,
                                    changed,
                                    project,
                                ))
                                .await
                                .map(|_| (revision, media))
                                .map_err(|err| format!("Browser recovery could not save. Download your project. {err:?}"));
                                *completed.borrow_mut() = Some(result);
                                wake.request_repaint();
                            });
                        }
                        Err(err) => {
                            *self.save_error.borrow_mut() = Some(err);
                            ctx.request_repaint_after(std::time::Duration::from_secs(3));
                        }
                    }
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(3.0 - now + self.last_save));
                }
            }
        }

        fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
            self.app.raw_input_hook(raw);
        }
        fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
            self.app.ui(ui);
            if self.app.dark != self.last_dark {
                self.last_dark = self.app.dark;
                save_theme(self.last_dark);
            }
            if !self.form_pending && self.app.take_form_changes() {
                let Ok(data) = self.app.local_form_bytes() else {
                    self.app.form_store_failed(true);
                    return;
                };
                if self.app.browser_checkpoint.is_none() {
                    self.checkpoint = u64::MAX;
                    ui.ctx().request_repaint();
                }
                self.form_pending = true;
                let completed = self.form_result.clone();
                let ctx = ui.ctx().clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let ok = wasm_bindgen_futures::JsFuture::from(save_forms(js_sys::Uint8Array::from(data.as_slice()))).await.is_ok();
                    completed.set(Some(ok));
                    ctx.request_repaint();
                });
            }
        }
    }

    pub fn start() {
        // Errors and panics go to the browser console.
        let _ = eframe::WebLogger::init(log::LevelFilter::Info);
        log::info!("StoryCraft {} starting", env!("CARGO_PKG_VERSION"));
        wasm_bindgen_futures::spawn_local(async {
            let Some(canvas) = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.get_element_by_id("storycraft"))
                .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
            else {
                log::error!("no <canvas id=\"storycraft\"> on the page");
                return;
            };
            let forms = wasm_bindgen_futures::JsFuture::from(load_forms()).await;
            let mut local_key = None;
            let recovered = wasm_bindgen_futures::JsFuture::from(load_recovery()).await.ok().and_then(|value| {
                if value.is_instance_of::<js_sys::Uint8Array>() {
                    return scriptcraft_engine::project::decode(&js_sys::Uint8Array::from(value).to_vec()).ok();
                }
                let records = value.dyn_into::<js_sys::Array>().ok()?;
                local_key = records.get(2).as_string();
                let metadata = records.get(0).dyn_into::<js_sys::Uint8Array>().ok()?.to_vec();
                let assets = records.get(1).dyn_into::<js_sys::Array>().ok()?;
                let media = assets
                    .iter()
                    .filter_map(|record| {
                        let pair = record.dyn_into::<js_sys::Array>().ok()?;
                        Some((pair.get(0).as_string()?, pair.get(1).dyn_into::<js_sys::Uint8Array>().ok()?.to_vec()))
                    })
                    .collect();
                scriptcraft_engine::project::restore_checkpoint(&metadata, media).ok()
            });
            let runner = eframe::WebRunner::new();
            let r = runner
                .start(
                    canvas,
                    eframe::WebOptions::default(),
                    Box::new(move |cc| {
                        let recovered_project = recovered.is_some();
                        let linked = recovered_project && local_key.is_some();
                        let mut app = ScriptApp::new(Session::new(recovered.unwrap_or_default()));
                        match forms {
                            Ok(v) if v.is_instance_of::<js_sys::Uint8Array>() => {
                                let data = js_sys::Uint8Array::from(v);
                                if data.length() <= 4 << 20 {
                                    app.restore_browser_forms(&data.to_vec(), local_key.filter(|_| recovered_project));
                                } else {
                                    app.form_store_failed(true);
                                }
                            }
                            Err(_) => app.form_store_failed(true),
                            _ => app.restore_browser_forms(b"[]", local_key.filter(|_| recovered_project)),
                        }
                        app.dark = dark_theme();
                        app.host = Some(Box::new(BrowserFiles { ctx: cc.egui_ctx.clone() }));
                        app.speaker = Some(Box::new(BrowserSpeech::new(cc.egui_ctx.clone())));
                        app.audio = Some(Box::new(BrowserAudio::default()));
                        app.printer = Some(Box::new(BrowserPrint::new()));
                        let (tx, rx) = std::sync::mpsc::channel();
                        app = app.with_control(rx);
                        let ctx = cc.egui_ctx.clone();
                        let request: craft_web_api::page::Request = Rc::new(move |method, params| {
                            let (request, reply) = scriptcraft_ui_egui::ControlRequest::new(method, params);
                            let _ = tx.send(request);
                            ctx.request_repaint();
                            Box::pin(craft_web_api::page::reply(reply))
                        });
                        let api = Rc::new(craft_web_api::page::PageApi::new("storycraft", craft_web_api::methods::Methods::default(), request));
                        if let Err(error) = api.install() {
                            log::error!("StoryCraft page API unavailable: {error:?}");
                        }
                        if linked {
                            app.browser_checkpoint = Some(app.session.revision());
                        }
                        if recovered_project {
                            app.session.status = "Recovered the last browser project".into();
                        }
                        Ok(Box::new(WebApp {
                            last_dark: app.dark,
                            app,
                            checkpoint: 0,
                            form_pending: false,
                            form_result: Rc::new(Default::default()),
                            media_saved: Default::default(),
                            save_pending: false,
                            save_result: Rc::new(Default::default()),
                            last_save: -3.0,
                            save_error: Rc::new(Default::default()),
                        }))
                    }),
                )
                .await;
            if let Err(e) = r {
                log::error!("StoryCraft failed to start: {e:?}");
            }
        });
    }
}

#[cfg(target_arch = "wasm32")]
fn main() {
    web::start();
}
