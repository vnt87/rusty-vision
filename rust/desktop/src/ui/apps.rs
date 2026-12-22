//! Connect apps: the agent apps found on this PC, and connecting them.

use crate::ui::theme::rgb;
use gpui_kit::component::button::ButtonVariants;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::*;
use gpui_kit::*;
use rustyvision::connect::{self, App, Status};
use rustyvision::i18n::{t, tf};
use rustyvision::sidecar::DataDirs;
use std::time::Duration;

use super::theme::{self, ACTIVE, GREEN, MUTED, PANEL, RED};

const TRY: &str = "Check my RustyVision setup and list the current projects.";
/// The shortest time the progress bar stays, so an install does not just flash.
const SHOWN: Duration = Duration::from_millis(900);

pub struct Apps {
    dirs: DataDirs,
    /// `None` until the first scan ends.
    apps: Option<Vec<App>>,
    busy: bool,
    /// The app being installed or uninstalled, and the label to show for it.
    working: Option<(String, &'static str)>,
    message: SharedString,
    failed: bool,
}

impl Apps {
    pub fn new(dirs: DataDirs, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            dirs,
            apps: None,
            busy: false,
            working: None,
            message: "".into(),
            failed: false,
        };
        this.reload(cx);
        this
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.act("list", None, cx);
    }

    /// Scans, or changes one app's settings, away from the window's thread.
    fn act(&mut self, action: &'static str, app: Option<App>, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.message = "".into();
        self.working = app.as_ref().map(|app| {
            let label = match action {
                "disconnect" => "Uninstalling…",
                _ if app.status == Status::NeedsUpdate => "Updating…",
                _ => "Installing…",
            };
            (app.id.clone(), label)
        });
        let command = connect::command(&self.dirs, action, app.as_ref().map(|a| a.id.as_str()));
        cx.spawn(async move |this, cx| {
            let shown = action != "list";
            let floor = cx.background_executor().timer(SHOWN);
            let done = cx
                .background_spawn(async move { connect::run(command) })
                .await;
            if shown {
                floor.await;
            }
            this.update(cx, |this, cx| {
                this.busy = false;
                this.working = None;
                this.failed = done.is_err();
                match done {
                    Ok(report) => {
                        if let Some(app) = app {
                            this.message = if action == "connect" {
                                let mut text =
                                    tf("Installed. Restart {} and ask: {}", &[&app.name, &t(TRY)]);
                                if report.skipped > 0 {
                                    text.push(' ');
                                    text.push_str(&tf(
                                        "Skill folders already there and left unchanged: {}.",
                                        &[&report.skipped],
                                    ));
                                }
                                text.into()
                            } else {
                                tf("Uninstalled from {}.", &[&app.name]).into()
                            };
                        }
                        this.apps = Some(report.apps);
                    }
                    Err(error) => this.message = format!("{error:#}").into(),
                }
                cx.notify();
            })
        })
        .detach();
        cx.notify();
    }

    fn row(&self, index: usize, app: &App, cx: &mut Context<Self>) -> Div {
        let (state, color) = match app.status {
            Status::NotConnected => (t("Not installed"), MUTED),
            Status::Connected => (t("Installed"), GREEN),
            Status::NeedsUpdate => (t("Needs update"), RED),
            Status::Conflict => (
                t("Has its own \"rustyvision\" entry, so it is left unchanged"),
                RED,
            ),
            Status::Error => (t("Its settings file cannot be read"), RED),
        };
        let (found, found_color) = if app.detected {
            (t("Detected"), GREEN)
        } else {
            (t("Not detected"), MUTED)
        };
        let badge = |text: &'static str, color: u32| {
            div()
                .px_2()
                .py_0p5()
                .rounded_full()
                .bg(rgb(ACTIVE))
                .text_xs()
                .text_color(rgb(color))
                .child(text)
        };
        let working = self
            .working
            .as_ref()
            .filter(|(id, _)| *id == app.id)
            .map(|&(_, label)| label);
        let button = |id: &'static str, icon: &str, text: &'static str, action: &'static str| {
            let app = app.clone();
            theme::pill((id, index), icon, text)
                .disabled(self.busy || !app.detected)
                .on_click(
                    cx.listener(move |this, _, _, cx| this.act(action, Some(app.clone()), cx)),
                )
        };
        let mut buttons = div().flex().flex_none().gap_2();
        if working.is_none() {
            if app.status == Status::NotConnected {
                buttons = buttons.child(button("install", "plug", "Install", "connect"));
            }
            if app.status == Status::NeedsUpdate {
                buttons = buttons.child(button("update", "plug", "Update", "connect"));
            }
            if matches!(app.status, Status::Connected | Status::NeedsUpdate) {
                buttons =
                    buttons.child(button("uninstall", "x", "Uninstall", "disconnect").danger());
            }
        }
        let text = div()
            .flex_1()
            .min_w_0()
            .v_flex()
            .gap_1()
            .child(div().font_bold().child(app.name.clone()))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(badge(found, found_color))
                    .child(badge(state, color)),
            )
            .children(app.detected.then(|| {
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(app.path.clone())
            }))
            .children(
                app.error
                    .clone()
                    .map(|error| div().text_xs().text_color(rgb(MUTED)).child(error)),
            );
        let mut row = theme::panel()
            .p_4()
            .v_flex()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(text)
                    .child(buttons),
            )
            .children(working.map(|label| {
                div()
                    .v_flex()
                    .gap_1()
                    .child(div().text_sm().child(t(label)))
                    .child(Progress::new(("progress", index)).loading(true))
            }));
        if !app.detected {
            row = row.opacity(0.45);
        }
        row
    }
}

impl Render for Apps {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Apps on this PC first.
        let mut apps = self.apps.clone().unwrap_or_default();
        apps.sort_by_key(|app| !app.detected);
        let none = self.apps.is_some() && !apps.iter().any(|app| app.detected);
        let rows: Vec<_> = apps
            .iter()
            .enumerate()
            .map(|(index, app)| self.row(index, app, cx))
            .collect();
        // An install shows its own progress on the row.
        let scanning = self.busy && self.working.is_none();
        let manual = connect::manual(&self.dirs);
        let copy = manual.clone();
        let refresh = theme::pill("rescan", "refresh-cw", "Refresh")
            .disabled(self.busy)
            .on_click(cx.listener(|this, _, _, cx| this.reload(cx)));
        div().id("apps").size_full().overflow_y_scroll().child(
            div()
                .v_flex()
                .gap_4()
                .p_7()
                .child(theme::header("Connect apps", [refresh.into_any_element()]))
                .child(div().text_sm().text_color(rgb(MUTED)).child(t("Let an outside coding agent control RustyVision on this PC over MCP. RustyVision has to be open while the agent uses it.")))
                .child(div().text_sm().text_color(rgb(MUTED)).child(t("Install adds RustyVision to the app's settings and copies its skills. Other settings stay as they are.")))
                .children(scanning.then(|| div().text_sm().child(t("Working…"))))
                .child(
                    div()
                        .text_sm()
                        .text_color(rgb(if self.failed { RED } else { GREEN }))
                        .child(self.message.clone()),
                )
                .children(rows)
                .children(none.then(|| div().text_sm().child(t("No supported app was found on this PC."))))
                .child(
                    div().flex().child(
                        theme::pill("copy-try", "copy", "Copy question").on_click(cx.listener(
                            |this, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(t(TRY).to_owned()));
                                this.failed = false;
                                this.message = t("Question copied.").into();
                                cx.notify();
                            },
                        )),
                    ),
                )
                .child(div().font_bold().child(t("Other app")))
                .child(div().text_sm().child(t("Add this to any MCP host that runs a local command.")))
                .child(
                    div()
                        .p_3()
                        .rounded(px(8.))
                        .bg(rgb(PANEL))
                        .text_xs()
                        .font_family("Consolas")
                        .child(manual),
                )
                .child(div().flex().child(
                    theme::pill("copy-config", "copy", "Copy settings").on_click(cx.listener(
                        move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()));
                            this.failed = false;
                            this.message = t("Settings copied.").into();
                            cx.notify();
                        },
                    )),
                )),
        )
    }
}
