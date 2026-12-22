//! Connect apps: the settings an outside agent needs to drive RustyVision.

use crate::ui::theme::rgb;
use gpui_kit::component::*;
use gpui_kit::*;
use rustyvision::i18n::{t, tf};
use rustyvision::{connect, sidecar::DataDirs};

use super::theme::{self, ACTIVE, BORDER, CARD, MUTED, PANEL};

const TRY: &str = "Check my RustyVision setup and list the current projects.";

pub struct Apps {
    dirs: DataDirs,
    app: usize,
    copied: &'static str,
}

impl Apps {
    pub fn new(dirs: DataDirs) -> Self {
        Self {
            dirs,
            app: 0,
            copied: "",
        }
    }
}

impl Render for Apps {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let node = std::env::var("RUSTYVISION_NODE").unwrap_or_else(|_| "node".to_owned());
        let config = connect::config(
            self.app,
            &node,
            &connect::bridge_script(),
            &self.dirs.connection(),
        );
        let (name, place) = connect::APPS[self.app];
        let apps: Vec<_> = connect::APPS
            .iter()
            .enumerate()
            .map(|(index, &(name, _))| {
                let row = div()
                    .id(("app", index))
                    .px_3()
                    .py_2()
                    .rounded(px(8.))
                    .cursor_pointer()
                    .text_sm()
                    .hover(|style| style.bg(rgb(ACTIVE)))
                    .child(name)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.app = index;
                        this.copied = "";
                        cx.notify();
                    }));
                if self.app == index {
                    row.bg(rgb(ACTIVE))
                } else {
                    row
                }
            })
            .collect();
        let copy = config.clone();
        div().id("apps").size_full().overflow_y_scroll().child(
            div()
                .v_flex()
                .gap_4()
                .p_7()
                .child(theme::header("Connect apps", []))
                .child(div().text_sm().text_color(rgb(MUTED)).child(t("Let an outside coding agent control RustyVision on this PC over MCP. RustyVision has to be open while the agent uses it.")))
                .child(
                    div()
                        .flex()
                        .bg(rgb(CARD))
                        .border_1()
                        .border_color(rgb(BORDER))
                        .rounded(px(12.))
                        .child(
                            div()
                                .w(px(220.))
                                .flex_none()
                                .v_flex()
                                .gap_1()
                                .p_2()
                                .border_r_1()
                                .border_color(rgb(BORDER))
                                .children(apps),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .v_flex()
                                .gap_3()
                                .p_6()
                                .child(div().text_lg().font_bold().child(name))
                                .child(div().text_sm().child(tf("1. Add this to {}", &[&place])))
                                .child(
                                    div()
                                        .p_3()
                                        .rounded(px(8.))
                                        .bg(rgb(PANEL))
                                        .text_xs()
                                        .font_family("Consolas")
                                        .child(config),
                                )
                                .child(div().flex().child(
                                    theme::pill("copy-config", "copy", "Copy settings").on_click(
                                        cx.listener(move |this, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                copy.clone(),
                                            ));
                                            this.copied = "Settings copied.";
                                            cx.notify();
                                        }),
                                    ),
                                ))
                                .child(
                                    div()
                                        .text_sm()
                                        .child(tf("2. Restart {} and ask: {}", &[&name, &t(TRY)])),
                                )
                                .child(div().flex().child(
                                    theme::pill("copy-try", "copy", "Copy question").on_click(
                                        cx.listener(|this, _, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                t(TRY).to_owned(),
                                            ));
                                            this.copied = "Question copied.";
                                            cx.notify();
                                        }),
                                    ),
                                ))
                                .child(div().text_sm().text_color(rgb(MUTED)).child(self.copied)),
                        ),
                ),
        )
    }
}
