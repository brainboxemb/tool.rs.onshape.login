#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() { eprintln!("The desktop application is supported on Windows."); }

#[cfg(windows)]
mod desktop {
    use eframe::egui;
    use onshape_login::{oauth, vault};
    use std::{path::PathBuf, sync::mpsc, time::{Duration, Instant}};
    use zeroize::{Zeroize, Zeroizing};

    struct Session { token: oauth::Token, expires: Instant }
    struct Outcome { grant: vault::Grant, session: Session, status: String }
    struct App {
        path: PathBuf,
        client_id: String,
        secret: Zeroizing<String>,
        remember: bool,
        grant: Option<vault::Grant>,
        session: Option<Session>,
        receiver: Option<mpsc::Receiver<Result<Outcome, String>>>,
        status: String,
        confirm_copy: bool,
    }

    impl App {
        fn new() -> Self {
            let path = vault::path().expect("Windows local application data");
            let grant = vault::load(&path).ok();
            let client_id = grant.as_ref().map(|g| g.client_id.clone()).unwrap_or_default();
            let secret = Zeroizing::new(grant.as_ref().map(|g| g.client_secret.clone()).unwrap_or_default());
            let status = if grant.is_some() { "Local encrypted grant found. Select Refresh." } else { "Enter your registered OAuth application credentials." }.into();
            Self { path, client_id, secret, remember: true, grant, session: None, receiver: None, status, confirm_copy: false }
        }
        fn start(&mut self, refresh: bool) {
            if self.receiver.is_some() { return; }
            let id = self.client_id.trim().to_owned();
            let secret = self.secret.clone();
            if id.is_empty() || secret.is_empty() { self.status = "Client ID and Client Secret are required.".into(); return; }
            let previous = if refresh {
                match self.grant.as_ref().filter(|g| g.client_id == id && g.client_secret == secret.as_str()) {
                    Some(g) => Some(Zeroizing::new(g.refresh_token.clone())),
                    None => { self.status = "No matching grant. Sign in first.".into(); return; }
                }
            } else { None };
            self.session = None;
            self.confirm_copy = false;
            let keep = self.remember;
            let path = self.path.clone();
            let (send, receive) = mpsc::channel();
            self.receiver = Some(receive);
            self.status = if refresh { "Refreshing access..." } else { "Waiting for authorization in your browser..." }.into();
            std::thread::spawn(move || {
                let outcome = (|| {
                    let token = if let Some(previous) = previous {
                        oauth::refresh(&id, &secret, &previous)?
                    } else {
                        oauth::login(&id, &secret, |url| webbrowser::open(url.as_str()).map_err(|_| "Could not open your browser.".into()))?
                    };
                    let grant = vault::Grant { client_id: id, client_secret: secret.to_string(), refresh_token: token.refresh_token.clone() };
                    let expires = Instant::now() + Duration::from_secs(token.expires_in);
                    let status = if (if keep { vault::save(&path, &grant) } else { vault::forget(&path) }).is_ok() {
                        "Access granted. Temporary token ready.".into()
                    } else {
                        "Access granted, but local storage could not be updated. Keep this session open.".into()
                    };
                    Ok(Outcome { grant, session: Session { token, expires }, status })
                })();
                let _ = send.send(outcome);
            });
        }
        fn poll(&mut self, ctx: &egui::Context) {
            if let Some(receiver) = &self.receiver {
                match receiver.try_recv() {
                    Ok(result) => {
                        self.receiver = None;
                        match result {
                            Ok(outcome) => { self.grant = Some(outcome.grant); self.session = Some(outcome.session); self.status = outcome.status; }
                            Err(error) => self.status = error,
                        }
                    }
                    Err(mpsc::TryRecvError::Disconnected) => { self.receiver = None; self.status = "Login worker stopped.".into(); }
                    Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(100)),
                }
            }
        }
    }

    impl eframe::App for App {
        fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
            self.poll(ctx);
            // Do not lose a rotating refresh token by closing while its
            // replacement is being received and persisted.
            if self.receiver.is_some() && ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.status = "Authorization is still running. Close after it completes.".into();
            }
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.heading("Onshape Login");
                ui.label("Read-only OAuth · Windows");
                ui.add_space(12.0);
                ui.label("Connected Desktop App · redirect http://localhost:8765");
                ui.add_space(8.0);
                let busy = self.receiver.is_some();
                ui.add_enabled_ui(!busy, |ui| {
                    egui::Grid::new("credentials").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                        ui.label("Client ID");
                        if ui.add(egui::TextEdit::singleline(&mut self.client_id).desired_width(365.0)).changed() {
                            self.session = None;
                            self.confirm_copy = false;
                        }
                        ui.end_row();
                        ui.label("Client Secret");
                        if ui.add(egui::TextEdit::singleline(&mut *self.secret).password(true).desired_width(365.0)).changed() {
                            self.session = None;
                            self.confirm_copy = false;
                        }
                        ui.end_row();
                    });
                    ui.checkbox(&mut self.remember, "Remember grant (Windows user encryption)");
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Sign in").clicked() { self.start(false); }
                        if ui.add_enabled(self.grant.is_some(), egui::Button::new("Refresh")).clicked() { self.start(true); }
                        let available = self.session.as_ref().is_some_and(|s| s.expires.saturating_duration_since(Instant::now()) > Duration::from_secs(60));
                        if ui.add_enabled(available, egui::Button::new("Copy access token")).clicked() { self.confirm_copy = true; }
                        if ui.button("Forget local grant").clicked() {
                            match vault::forget(&self.path) {
                                Ok(()) => { self.grant = None; self.session = None; self.secret.zeroize(); self.confirm_copy = false; self.status = "Local grant removed. Revoke authorization in Onshape separately.".into(); }
                                Err(e) => self.status = e,
                            }
                        }
                    });
                });
                ui.separator();
                ui.label(&self.status);
                if let Some(session) = &self.session {
                    let remaining = session.expires.saturating_duration_since(Instant::now()).as_secs();
                    ui.label(format!("Access token lifetime: {} min {} sec", remaining / 60, remaining % 60));
                    ctx.request_repaint_after(Duration::from_secs(1));
                }
                ui.add_space(12.0);
                ui.label("Only transfer the temporary token to a PRIVATE repository secret:");
                ui.monospace("ONSHAPE_OAUTH_ACCESS_TOKEN");
                ui.small("Never share your Client Secret or refresh token. Clipboard history may retain copied values.");
            });
            if self.confirm_copy {
                egui::Window::new("Copy temporary credential").collapsible(false).resizable(false).show(ctx, |ui| {
                    ui.label("Only paste into the private GitHub Actions secret.");
                    ui.label("Disable clipboard synchronization and clear history after use.");
                    ui.horizontal(|ui| {
                        if ui.button("Copy").clicked() {
                            if let Some(session) = &self.session {
                                if session.expires.saturating_duration_since(Instant::now()) > Duration::from_secs(60) {
                                    ctx.copy_text(session.token.access_token.clone());
                                    self.status = "Temporary access token copied.".into();
                                }
                            }
                            self.confirm_copy = false;
                        }
                        if ui.button("Cancel").clicked() { self.confirm_copy = false; }
                    });
                });
            }
        }
    }

    // Launch the real packaged application with an isolated, credential-free
    // window. The CI smoke test checks that eframe renders a frame and exits.
    struct SmokeApp { frames: std::sync::Arc<std::sync::atomic::AtomicU8> }
    impl eframe::App for SmokeApp {
        fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.heading("Onshape Login");
                ui.label("Credential-free packaged executable check");
            });
            let frames = self.frames.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if frames >= 3 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
    }

    pub fn smoke() -> eframe::Result<u8> {
        let frames = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(0));
        let counter = frames.clone();
        let options = eframe::NativeOptions {
            renderer: eframe::Renderer::Glow,
            viewport: egui::ViewportBuilder::default().with_inner_size([570.0, 350.0]),
            ..Default::default()
        };
        eframe::run_native("Onshape Login - smoke test", options, Box::new(move |cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(SmokeApp { frames: counter }))
        }))?;
        Ok(frames.load(std::sync::atomic::Ordering::Relaxed))
    }

    pub fn run() -> eframe::Result<()> {
        // Exclusive current-user file lock prevents concurrent refresh-token rotation.
        let path = vault::path().expect("Windows local application data");
        std::fs::create_dir_all(path.parent().unwrap()).expect("Vault directory");
        let lock = std::fs::OpenOptions::new().create(true).read(true).write(true).truncate(false)
            .open(path.with_extension("lock")).expect("Vault lock");
        if lock.try_lock().is_err() { return Ok(()); }
        let options = eframe::NativeOptions {
            renderer: eframe::Renderer::Glow,
            viewport: egui::ViewportBuilder::default().with_inner_size([570.0, 350.0]).with_min_inner_size([550.0, 330.0]),
            ..Default::default()
        };
        eframe::run_native("Brainbox Onshape Login", options, Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            Ok(Box::new(App::new()))
        }))
    }
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    if std::env::args_os().nth(1).is_some_and(|arg| arg == "--smoke-test") {
        let result = desktop::smoke();
        // Windows GUI subsystem has no console; give CI an explicit result.
        if let Some(path) = std::env::var_os("ONSHAPE_SMOKE_REPORT") {
            let report = match &result {
                Ok(frames) => format!("GUI smoke test completed: {frames} frames"),
                Err(error) => format!("GUI smoke test failed: {error:?}"),
            };
            let _ = std::fs::write(path, report);
        }
        if matches!(result, Ok(frames) if frames >= 3) {
            std::process::ExitCode::SUCCESS
        } else {
            std::process::ExitCode::FAILURE
        }
    } else {
        match desktop::run() {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(_) => std::process::ExitCode::FAILURE,
        }
    }
}
