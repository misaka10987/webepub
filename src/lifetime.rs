use axum::{
    body::{Body, to_bytes},
    http::header::*,
    response::Response,
};
use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::watch;
use uuid::Uuid;

#[derive(Clone)]
pub struct Activity {
    pages: Arc<Mutex<HashSet<String>>>,
    changed: watch::Sender<bool>,
    timeout: Option<Duration>,
}

impl Activity {
    pub fn new(timeout: Option<Duration>) -> Self {
        Self {
            pages: Default::default(),
            changed: watch::channel(false).0,
            timeout,
        }
    }
    pub fn request(&self) {
        self.changed.send_replace(false);
    }
    pub fn leave(&self, id: &str) {
        let mut pages = self.pages.lock().unwrap();
        if pages.remove(id) && pages.is_empty() {
            self.changed.send_replace(true);
        }
    }
    pub async fn shutdown(self) {
        let Some(limit) = self.timeout else {
            return std::future::pending().await;
        };
        let mut changes = self.changed.subscribe();
        loop {
            // Wait for the next document on navigation. Missing beacons, suspended
            // tabs and back/forward cache entries fall back to the full timeout.
            let wait = if *changes.borrow_and_update() {
                limit.min(Duration::from_secs(15))
            } else {
                limit
            };
            if tokio::time::timeout(wait, changes.changed()).await.is_err() {
                break;
            }
        }
        tracing::info!("Reader inactive, shutting down");
    }
    pub async fn track(&self, response: &mut Response) -> String {
        let Some(limit) = self.timeout else {
            return String::new();
        };
        if !response.headers().get(CONTENT_TYPE).is_some_and(|v| {
            v == "text/html; charset=utf-8" || v == "application/xhtml+xml; charset=utf-8"
        }) {
            return String::new();
        }
        let id = Uuid::new_v4().simple().to_string();
        let interval = (limit.as_millis() / 3).clamp(100, 30000);
        let bytes = to_bytes(std::mem::take(response.body_mut()), usize::MAX)
            .await
            .expect("in-memory HTML");
        let html = std::str::from_utf8(&bytes).expect("UTF-8 HTML");
        let script = format!(
            r#"<script data-webepub="" id="webepub-activity" nonce="{id}">
setInterval(() => fetch('/_alive'), {interval});
addEventListener('pagehide', event => {{
    if (!event.persisted) navigator.sendBeacon('/_leave/{id}');
}});
</script>"#
        );
        let mut page = html.to_owned();
        page.insert_str(html.rfind("</body>").unwrap_or(html.len()), &script);
        *response.body_mut() = Body::from(page);
        response.headers_mut().remove(CONTENT_LENGTH);
        self.pages.lock().unwrap().insert(id.clone());
        self.request();
        format!("script-src 'nonce-{id}'; connect-src 'self';")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::{advance, sleep};

    #[tokio::test(start_paused = true)]
    async fn wait_for_last_tab_and_cancel_on_navigation() {
        let activity = Activity::new(Some(Duration::from_secs(3600)));
        activity
            .pages
            .lock()
            .unwrap()
            .extend(["one".into(), "two".into()]);
        let exit = tokio::spawn(activity.clone().shutdown());
        activity.leave("one");
        sleep(Duration::from_secs(20)).await;
        assert!(!exit.is_finished());
        activity.leave("two");
        sleep(Duration::from_secs(10)).await;
        activity.request();
        sleep(Duration::from_secs(20)).await;
        assert!(!exit.is_finished());
        activity.pages.lock().unwrap().insert("three".into());
        activity.leave("three");
        tokio::task::yield_now().await;
        advance(Duration::from_secs(16)).await;
        tokio::task::yield_now().await;
        assert!(exit.is_finished());
    }
}
