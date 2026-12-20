//! Isolated NCES content hosted in a rectangle owned by the course dialog.
use crate::nces::{Route, SignIn, browsing, destination, trusted};
use reqwest::Url;
use serde::Deserialize;
use tao::{event_loop::EventLoopProxy, window::Window};
use wry::{NewWindowResponse, PageLoadEvent, WebView, WebViewBuilder};

#[cfg(target_os = "linux")]
use {gtk::prelude::*, tao::platform::unix::WindowExtUnix, wry::WebViewBuilderExtUnix};

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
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

pub struct Browser {
    // Drop child views before their container.
    current: Option<Panel>,
    member: Option<Panel>,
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

    fn close(&mut self, reset: bool) -> wry::Result<()> {
        #[cfg(target_os = "linux")]
        self.frame.hide();
        if reset {
            self.member = None;
        }
        if let Some(panel) = self.current.take() {
            if !reset
                && panel.mode == Mode::Campus
                && let Ok(url) = Url::parse(&panel.view.url()?)
                && browsing(&url)
            {
                panel.view.set_visible(false)?;
                self.member = Some(panel);
            }
            self.app.focus()?;
        }
        Ok(())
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
            let _ = self.close(false);
            let _ = self.notify("", "failed");
        }
    }

    fn update(&mut self, window: &Window, event: Event) -> wry::Result<()> {
        match event {
            Event::Reset => self.close(true),
            Event::Close => self.close(false),
            Event::Resize { insets } => self.resize(window, insets),
            Event::Open { code, mode, insets } => {
                if code.trim().is_empty() || code.len() > 160 {
                    return Ok(());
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
                self.resize(window, insets)?;
                #[cfg(target_os = "linux")]
                self.frame.show();
                let view = &self.current.as_ref().unwrap().view;
                view.set_visible(true)?;
                view.focus()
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
            Event::Page { id, host, state }
                if self.current.as_ref().is_some_and(|p| p.id == id) =>
            {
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
    fn ipc_only_manages_the_course_panel() {
        assert!(serde_json::from_str::<Event>(r#"{"action":"open","mode":"campus","code":"AI303","insets":{"top":92,"bottom":42,"left":60,"right":60}}"#).is_ok());
        for action in ["back", "reload", "navigate", "school", "page"] {
            let json = serde_json::json!({"action":action,"id":1,"login":"https://cas.sustech.edu.cn/","url":"https://ncesnext.com","host":"ncesnext.com","state":"ready"});
            assert!(serde_json::from_value::<Event>(json).is_err());
        }
    }
}
