//! The course dialog and MCP settings share one isolated NCES campus view.
use crate::nces::{ACCOUNT_STATE, Route, SignIn, browsing, destination, trusted};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use tao::{event_loop::EventLoopProxy, window::Window};
use tokio::sync::oneshot;
use wry::{NewWindowResponse, PageLoadEvent, WebView, WebViewBuilder};

#[cfg(target_os = "linux")]
use {gtk::prelude::*, tao::platform::unix::WindowExtUnix, wry::WebViewBuilderExtUnix};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, ts_rs::TS)]
#[serde(rename_all = "lowercase")]
#[ts(
    export,
    rename = "ReviewMode",
    rename_all = "lowercase",
    export_to = "../../frontend/src/bindings/ReviewMode.ts"
)]
pub enum Mode {
    #[default]
    Guest,
    Campus,
}

#[derive(Clone, Copy, Deserialize)]
pub struct Insets {
    top: u32,
    right: u32,
    bottom: u32,
    left: u32,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub enum Event {
    Connect,
    Probe,
    Cancel,
    Open {
        code: String,
        mode: Mode,
        insets: Insets,
    },
    Resize {
        insets: Insets,
    },
    Close,
    Reset,
    #[serde(skip)]
    Reconnect {
        stop: tokio_util::sync::CancellationToken,
        ready: oneshot::Sender<Result<(), &'static str>>,
    },
    #[serde(skip)]
    Checked {
        id: u64,
        account: String,
    },
    #[serde(skip)]
    Inspect(crate::agent::Inspection),
    #[serde(skip)]
    Preview {
        plan: serde_json::Value,
        stop: tokio_util::sync::CancellationToken,
    },
    #[serde(skip)]
    School {
        id: u64,
        login: Url,
    },
    #[serde(skip)]
    Navigate {
        id: u64,
        url: String,
    },
    #[serde(skip)]
    Page {
        id: u64,
        host: String,
        state: String,
    },
}

struct Panel {
    id: u64,
    mode: Mode,
    view: WebView,
}

impl Panel {
    fn on_nces(&self) -> wry::Result<bool> {
        Ok(Url::parse(&self.view.url()?).is_ok_and(|url| browsing(&url)))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Login {
    CheckExisting,
    Silent,
    Interactive,
}

pub struct Browser {
    // Drop child views before their container.
    current: Option<Panel>,
    member: Option<Panel>,
    login: Option<Login>,
    waiting: Option<oneshot::Sender<Result<(), &'static str>>>,
    next_id: u64,
    app: WebView,
    proxy: EventLoopProxy<Event>,
    #[cfg(target_os = "linux")]
    frame: gtk::Box,
}

impl Browser {
    pub fn mount(
        window: &Window,
        builder: WebViewBuilder<'_>,
        proxy: EventLoopProxy<Event>,
    ) -> wry::Result<Self> {
        #[cfg(target_os = "linux")]
        let (app, frame) = {
            let overlay = gtk::Overlay::new();
            window
                .default_vbox()
                .unwrap()
                .pack_start(&overlay, true, true, 0);
            let app = builder.build_gtk(&overlay)?;
            let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
            frame.set_no_show_all(true);
            overlay.add_overlay(&frame);
            overlay.show();
            (app, frame)
        };
        #[cfg(not(target_os = "linux"))]
        let app = builder.build(window)?;
        Ok(Self {
            current: None,
            member: None,
            login: None,
            waiting: None,
            next_id: 0,
            app,
            proxy,
            #[cfg(target_os = "linux")]
            frame,
        })
    }

    fn create(&mut self, window: &Window, mode: Mode, url: Url) -> wry::Result<Panel> {
        self.next_id += 1;
        let id = self.next_id;
        let nav = self.proxy.clone();
        let popup = self.proxy.clone();
        let progress = self.proxy.clone();
        let login = SignIn::new(mode == Mode::Campus);
        let builder = WebViewBuilder::new()
            .with_incognito(true)
            .with_visible(false)
            .with_url(url.as_str())
            .with_navigation_handler(move |uri| {
                let Some(url) = Url::parse(&uri).ok().filter(trusted) else {
                    let _ = nav.send_event(Event::Page {
                        id,
                        host: String::new(),
                        state: "blocked".into(),
                    });
                    return false;
                };
                let event = match login.route(&url) {
                    Route::Follow => return true,
                    Route::GoTo(next) => Event::Navigate {
                        id,
                        url: next.into(),
                    },
                    Route::School => Event::School { id, login: url },
                };
                let _ = nav.send_event(event);
                false
            })
            .with_download_started_handler(|_, _| false)
            .with_new_window_req_handler(move |url, _| {
                let _ = popup.send_event(Event::Navigate { id, url });
                NewWindowResponse::Deny
            })
            .with_on_page_load_handler(move |event, uri| {
                let Some(url) = Url::parse(&uri).ok().filter(trusted) else {
                    return;
                };
                let state = match event {
                    PageLoadEvent::Started => "loading",
                    PageLoadEvent::Finished => "ready",
                };
                // Only the origin label reaches React. No authorization URL or
                // search contents are sent over the local IPC channel.
                let _ = progress.send_event(Event::Page {
                    id,
                    host: url.host_str().unwrap().into(),
                    state: state.into(),
                });
            });
        #[cfg(windows)]
        let builder = {
            use wry::WebViewBuilderExtWindows;
            builder.with_profile_name(if mode == Mode::Campus {
                "NCES"
            } else {
                "Guest"
            })
        };
        #[cfg(target_os = "linux")]
        let view = {
            let _ = window;
            builder.build_gtk(&self.frame)?
        };
        #[cfg(not(target_os = "linux"))]
        let view = builder.build_as_child(window)?;
        Ok(Panel { view, mode, id })
    }

    fn resize(&self, window: &Window, margins: Insets) -> wry::Result<()> {
        let Some(panel) = &self.current else {
            return Ok(());
        };
        let size = window.inner_size().to_logical::<u32>(window.scale_factor());
        let Insets {
            top,
            right,
            bottom,
            left,
        } = margins;
        if left.saturating_add(right) >= size.width || top.saturating_add(bottom) >= size.height {
            return Ok(());
        }
        #[cfg(target_os = "linux")]
        {
            let _ = panel;
            self.frame.set_margin_top(top as i32);
            self.frame.set_margin_bottom(bottom as i32);
            self.frame.set_margin_start(left as i32);
            self.frame.set_margin_end(right as i32);
        }
        #[cfg(not(target_os = "linux"))]
        panel.view.set_bounds(wry::Rect {
            position: wry::dpi::LogicalPosition::new(left, top).into(),
            size: wry::dpi::LogicalSize::new(size.width - left - right, size.height - top - bottom)
                .into(),
        })?;
        Ok(())
    }

    fn show(&self, window: &Window, insets: Insets) -> wry::Result<()> {
        self.resize(window, insets)?;
        #[cfg(target_os = "linux")]
        self.frame.show();
        let view = &self.current.as_ref().unwrap().view;
        view.set_visible(true)?;
        view.focus()
    }

    fn close(&mut self, reset: bool) -> wry::Result<()> {
        #[cfg(target_os = "linux")]
        self.frame.hide();
        if reset {
            self.member = None;
        }
        let pending = self.login.take();
        if reset || pending.is_some() {
            self.waiting = None;
        }
        if let Some(panel) = self.current.take() {
            if !reset && pending.is_none() && panel.mode == Mode::Campus && panel.on_nces()? {
                panel.view.set_visible(false)?;
                self.member = Some(panel);
            }
            self.app.focus()?;
        }
        Ok(())
    }

    fn sign_in(&mut self, window: &Window) -> wry::Result<()> {
        // A completed course view has already consumed its one SSO attempt.
        self.current = Some(self.create(window, Mode::Campus, destination("", true))?);
        self.login = Some(Login::Silent);
        Ok(())
    }

    fn probe(&mut self, window: &Window) -> wry::Result<()> {
        let (Some(login), Some(panel)) = (self.login, &self.current) else {
            return Ok(());
        };
        if !panel.on_nces()? {
            // An expired view may have navigated back to the sign-in page.
            if login == Login::CheckExisting {
                return self.sign_in(window);
            }
            return Ok(());
        }
        let id = panel.id;
        let proxy = self.proxy.clone();
        panel.view.evaluate_script_with_callback(
            &format!("{ACCOUNT_STATE}(document)"),
            move |raw| {
                let account = serde_json::from_str(&raw).unwrap_or_default();
                let _ = proxy.send_event(Event::Checked { id, account });
            },
        )
    }

    pub fn accepts_school_login(&self, id: u64) -> bool {
        self.current
            .as_ref()
            .is_some_and(|p| p.id == id && p.mode == Mode::Campus)
    }

    fn notify(&self, host: &str, state: &str) -> wry::Result<()> {
        let detail = serde_json::json!({ "host": host, "state": state });
        self.app.evaluate_script(&format!(
            "window.dispatchEvent(new CustomEvent('coursys-review',{{detail:{detail}}}))"
        ))
    }

    pub fn handle(&mut self, window: &Window, event: Event) {
        if let Err(error) = self.update(window, event) {
            tracing::warn!(kind = ?std::mem::discriminant(&error), "NCES view unavailable");
            self.waiting = None;
            let _ = self.close(false);
            let _ = self.notify("", "failed");
        }
    }

    fn update(&mut self, window: &Window, event: Event) -> wry::Result<()> {
        match event {
            Event::Preview { plan, stop } => {
                if !stop.is_cancelled() {
                    self.app.evaluate_script(&format!(
                        "window.dispatchEvent(new CustomEvent('coursys-preview',{{detail:{plan}}}))"
                    ))?;
                }
                Ok(())
            }
            Event::Inspect(task) => {
                task.run(self.member.as_ref().map(|p| &p.view));
                Ok(())
            }
            Event::Reconnect { stop, ready } => {
                if stop.is_cancelled() || ready.is_closed() {
                    return Ok(());
                }
                if self.login.is_none() {
                    // Never replace the user's open course with a background request.
                    if self.current.is_some() {
                        let _ = ready.send(Err("请先关闭课程评价窗口"));
                        return Ok(());
                    }
                    // A freshly loaded course reported sign-out. The old
                    // page's header can still claim that it is signed in.
                    self.member = None;
                    self.notify("", "reconnect")?;
                }
                self.waiting = Some(ready);
                Ok(())
            }
            Event::Reset => self.close(true),
            Event::Close => self.close(false),
            // Delayed cleanup from a background login must not close a course.
            Event::Cancel if self.login.is_some() => self.close(false),
            Event::Connect => {
                if self.current.is_some() {
                    if self.login.is_none() {
                        self.waiting = None;
                        self.notify("", "cancelled")?;
                    }
                    return Ok(());
                }
                if let Some(panel) = self.member.take() {
                    self.current = Some(panel);
                    self.login = Some(Login::CheckExisting);
                    self.probe(window)
                } else {
                    self.sign_in(window)
                }
            }
            Event::Probe => self.probe(window),
            Event::Checked { id, account }
                if self.login.is_some() && self.accepts_school_login(id) =>
            {
                match account.as_str() {
                    "member" => {
                        self.login = None;
                        self.close(false)?;
                        // A navigation may have superseded this asynchronous check.
                        let waiting = self.waiting.take();
                        if self.member.is_none() {
                            return self.notify("", "failed");
                        }
                        if let Some(ready) = waiting {
                            let _ = ready.send(Ok(()));
                        }
                        self.notify("", "signed-in")
                    }
                    _ if self.login == Some(Login::CheckExisting) => self.sign_in(window),
                    "verify" if self.login == Some(Login::Silent) => self.notify("", "interactive"),
                    "login" if self.login == Some(Login::Silent) => self.notify("", "guest"),
                    _ => Ok(()),
                }
            }
            Event::Resize { insets } if self.login == Some(Login::Silent) => {
                self.login = Some(Login::Interactive);
                self.show(window, insets)
            }
            Event::Resize { insets } => self.resize(window, insets),
            Event::Open { code, mode, insets } => {
                if code.trim().is_empty() || code.len() > 160 {
                    return Ok(());
                }
                if self.login.is_some() {
                    self.notify("", "cancelled")?;
                }
                self.close(false)?;
                let panel = if mode == Mode::Campus
                    && let Some(p) = self.member.take()
                {
                    p.view.load_url(destination(&code, false).as_str())?;
                    p
                } else {
                    self.create(window, mode, destination(&code, mode == Mode::Campus))?
                };
                self.current = Some(panel);
                self.show(window, insets)
            }
            Event::Navigate { id, url } => {
                let Some(panel) = self.current.as_ref().filter(|p| p.id == id) else {
                    return Ok(());
                };
                if Url::parse(&url).is_ok_and(|url| trusted(&url)) {
                    panel.view.load_url(&url)
                } else {
                    self.notify("", "blocked")
                }
            }
            Event::Page { id, host, state } => {
                let Some(panel) = self.current.as_ref().filter(|panel| panel.id == id) else {
                    return Ok(());
                };
                // A slow NCES app isn't a prompt. Wait for its account header.
                if self.login == Some(Login::Silent) && state == "ready" && !panel.on_nces()? {
                    return self.notify(&host, "prompt");
                }
                self.notify(&host, &state)
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_can_request_campus_sign_in_but_cannot_report_its_result() {
        assert!(serde_json::from_str::<Event>(r#"{"action":"open","mode":"campus","code":"AI303","insets":{"top":92,"bottom":42,"left":60,"right":60}}"#).is_ok());
        assert!(matches!(
            serde_json::from_str::<Event>(r#"{"action":"connect"}"#),
            Ok(Event::Connect)
        ));
        assert!(
            serde_json::from_str::<Event>(r#"{"action":"checked","id":1,"account":"member"}"#)
                .is_err()
        );
        for action in [
            "back",
            "reload",
            "navigate",
            "school",
            "page",
            "inspect",
            "preview",
            "reconnect",
        ] {
            let json = serde_json::json!({"action":action,"id":1,"login":"https://cas.sustech.edu.cn/","url":"https://ncesnext.com","host":"ncesnext.com","state":"ready"});
            assert!(serde_json::from_value::<Event>(json).is_err());
        }
    }
}
