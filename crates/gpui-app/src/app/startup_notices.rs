//! What a launch tells the user once: the last crash, and a newer release.

use std::path::Path;

use gpui_kit::Context;

use super::MigrationShell;

impl MigrationShell {
    pub(super) fn report_last_crash(&mut self, data_dir: &Path) {
        match db_pro_runtime::take_unseen_crash_report(data_dir) {
            Ok(Some(report)) => self.feedback.notify_info(
                "DB Pro hit an internal error",
                format!(
                    "A crash report from an earlier session was saved to {}. It has not been sent anywhere.",
                    report.display()
                ),
            ),
            Ok(None) => {}
            Err(error) => tracing::warn!(%error, "could not look for crash reports"),
        }
    }

    /// Silent unless there is something to say: being offline is not a problem to report.
    pub(super) fn check_for_updates_on_startup(&mut self, cx: &mut Context<Self>) {
        let check = self
            ._runtime
            .spawn(db_pro_runtime::check_for_update(env!("CARGO_PKG_VERSION")));
        cx.spawn(async move |this, cx| match check.await {
            Ok(Ok(Some(update))) => {
                let shown = this.update(cx, |shell, cx| {
                    shell.feedback.notify_info_with_link(
                        format!("DB Pro {} is available", update.version),
                        "A newer release is ready to download.",
                        "Open release page",
                        update.page_url,
                    );
                    cx.notify();
                });
                if let Err(error) = shown {
                    tracing::debug!(%error, "the window closed before the update notice");
                }
            }
            Ok(Ok(None)) => {}
            Ok(Err(error)) => tracing::debug!(%error, "update check failed"),
            Err(error) => tracing::warn!(%error, "update check did not finish"),
        })
        .detach();
    }
}
