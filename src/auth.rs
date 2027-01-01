use crate::{
    Bus, Msg,
    api::{Api, GQL, ROOT},
};
use eframe::egui;
use serde_json::Value;
use wry::{WebContext, WebView, WebViewBuilder};

pub struct Login {
    view: WebView,
    _profile: WebContext,
    pub interactive: bool,
    pub host: String,
    pub since: std::time::Instant,
}
impl Login {
    pub fn start(
        frame: &eframe::Frame,
        bus: Bus,
        interactive: bool,
        attempt: u64,
    ) -> Result<Self, String> {
        let dir = {
            std::path::PathBuf::from(
                std::env::var_os("LOCALAPPDATA").ok_or("Нет папки приложения")?,
            )
            .join("ZvukNocturne/Zvuk")
        };
        let mut profile = WebContext::new(Some(dir));
        let nav = bus.clone();
        let script = include_str!("login.js")
            .replace("INTERACTIVE", if interactive { "true" } else { "false" });
        let view = WebViewBuilder::new_with_web_context(&mut profile)
            .with_visible(false)
            .with_focused(false)
            .with_bounds(wry::Rect {
                position: wry::dpi::LogicalPosition::new(0, 64).into(),
                size: wry::dpi::LogicalSize::new(1150, 720).into(),
            })
            .with_navigation_handler(|url| url.starts_with("https://"))
            .with_on_page_load_handler(move |event, url| {
                if matches!(event, wry::PageLoadEvent::Started) {
                    let host = reqwest::Url::parse(&url)
                        .ok()
                        .and_then(|u| u.host_str().map(str::to_string))
                        .unwrap_or_default();
                    nav.send(Msg::Host(attempt, host))
                }
            })
            .with_initialization_script(script)
            .with_ipc_handler(move |req| {
                if req.uri().scheme_str() == Some("https")
                    && req.uri().host() == Some("zvuk.com")
                    && req.body().len() < 352 * 1024
                    && let Ok(data) = serde_json::from_str::<Value>(req.body())
                {
                    bus.send(Msg::Profile(attempt, data))
                }
            })
            .with_url(ROOT)
            .build_as_child(frame)
            .map_err(|_| "Не удалось открыть WebView2 для входа.")?;
        Ok(Self {
            view,
            _profile: profile,
            interactive,
            host: String::new(),
            since: std::time::Instant::now(),
        })
    }
    pub fn navigate(&mut self, host: String) {
        if self.host != host {
            self.since = std::time::Instant::now();
        }
        self.host = host;
        let show = self.interactive && self.host != "zvuk.com";
        let _ = self.view.set_visible(show);
        if show {
            let _ = self.view.focus();
        }
    }
    pub fn bounds(&self, ctx: &egui::Context) {
        let size = ctx.screen_rect().size();
        let scale = ctx.pixels_per_point();
        let _ = self.view.set_bounds(wry::Rect {
            position: wry::dpi::PhysicalPosition::new(0, (64. * scale) as i32).into(),
            size: wry::dpi::PhysicalSize::new(
                (size.x * scale) as u32,
                ((size.y - 64.) * scale) as u32,
            )
            .into(),
        });
    }
    pub fn session(&self, v: &Value) -> Result<Api, String> {
        let cookies = self
            .view
            .cookies_for_url(GQL)
            .map_err(|_| "Не удалось открыть сессию.")?
            .into_iter()
            .map(|c| format!("{}={}", c.name(), c.value()))
            .collect::<Vec<_>>()
            .join("; ");
        Api::new(v, &cookies)
    }
}
