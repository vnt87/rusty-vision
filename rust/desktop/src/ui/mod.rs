//! The window: a sidebar and one screen. The canvas takes the whole window.

mod adapt;
mod apps;
mod assets;
mod canvas;
mod director;
mod editor;
mod home;
mod interactive;
mod playback;
mod plugins;
mod posters;
mod settings;
mod skills;
mod start;
mod storyboard;
mod templates;
pub mod theme;

use crate::ui::theme::rgb;
use gpui_kit::component::*;
use gpui_kit::*;
use rustyvision::i18n::t;
use rustyvision::{
    api::Api,
    model::Project,
    sidecar::{self, DataDirs, Sidecar},
};

use theme::{ACTIVE, BORDER, MUTED, TEXT};

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Start,
    Projects,
    Skills,
    Apps,
    Plugins,
    Canvas,
    Interactive,
    Adapt,
    Assets,
    Templates,
    Settings,
}

enum Server {
    Starting,
    Running(
        Api,
        #[expect(dead_code, reason = "dropping it stops the server")] Sidecar,
    ),
    Failed(String),
}

pub struct Shell {
    dirs: DataDirs,
    server: Server,
    tab: Tab,
    start: Option<Entity<start::Start>>,
    skills: Option<Entity<skills::Skills>>,
    apps: Option<Entity<apps::Apps>>,
    plugins: Option<Entity<plugins::Plugins>>,
    home: Option<Entity<home::Home>>,
    canvas: Option<Entity<canvas::CanvasScreen>>,
    interactive: Option<Entity<interactive::Interactive>>,
    adapt: Option<Entity<adapt::Adapt>>,
    assets: Option<Entity<assets::Assets>>,
    templates: Option<Entity<templates::Templates>>,
    settings: Option<Entity<settings::Settings>>,
    subscriptions: Vec<Subscription>,
    canvas_subscription: Option<Subscription>,
}

impl Shell {
    pub fn new(dirs: DataDirs, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let start = dirs.clone();
        cx.spawn_in(window, async move |this, cx| {
            let started = cx
                .background_spawn(async move { sidecar::start(&start) })
                .await;
            this.update_in(cx, |this, window, cx| {
                match started {
                    Ok((child, api)) => {
                        this.server = Server::Running(api, child);
                        this.show(Tab::Start, window, cx);
                    }
                    Err(error) => this.server = Server::Failed(format!("{error:#}")),
                }
                cx.notify();
            })
        })
        .detach();
        // Edits still waiting for the save delay must reach disk before exit.
        let quit = cx.on_app_quit(|this: &mut Self, cx| {
            if let Some(canvas) = &this.canvas {
                canvas.update(cx, |canvas, _| canvas.save_now());
            }
            async {}
        });
        // Ctrl+, opens Settings from any screen, whatever holds the keyboard.
        let shell = cx.weak_entity();
        let shortcut = cx.intercept_keystrokes(move |event, window, cx| {
            let keys = &event.keystroke;
            if keys.key != "," || !keys.modifiers.control || keys.modifiers.alt {
                return;
            }
            cx.stop_propagation();
            shell
                .update(cx, |this, cx| {
                    // Opening it again would clear whatever is being typed there.
                    if this.tab != Tab::Settings {
                        this.show(Tab::Settings, window, cx);
                        cx.notify();
                    }
                })
                .ok();
        });
        Self {
            dirs,
            server: Server::Starting,
            tab: Tab::Start,
            start: None,
            skills: None,
            apps: None,
            plugins: None,
            home: None,
            canvas: None,
            interactive: None,
            adapt: None,
            assets: None,
            templates: None,
            settings: None,
            subscriptions: vec![quit, shortcut],
            canvas_subscription: None,
        }
    }

    fn api(&self) -> Option<Api> {
        match &self.server {
            Server::Running(api, _) => Some(api.clone()),
            _ => None,
        }
    }

    /// Switches screens, creating or refreshing the one shown.
    fn show(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        let Some(api) = self.api() else {
            return;
        };
        self.tab = tab;
        match tab {
            Tab::Start => match &self.start {
                Some(start) => start.update(cx, |start, cx| start.reload(cx)),
                None => {
                    let start = cx.new(|cx| start::Start::new(api, window, cx));
                    self.subscriptions
                        .push(cx.subscribe_in(&start, window, Self::open_event));
                    self.start = Some(start);
                }
            },
            Tab::Apps => match &self.apps {
                Some(apps) => apps.update(cx, |apps, cx| apps.reload(cx)),
                None => {
                    let dirs = self.dirs.clone();
                    self.apps = Some(cx.new(|cx| apps::Apps::new(dirs, cx)));
                }
            },
            Tab::Plugins => {
                if self.plugins.is_none() {
                    let plugins = cx.new(|cx| plugins::Plugins::new(api, cx));
                    self.subscriptions
                        .push(cx.subscribe_in(&plugins, window, Self::open_event));
                    self.plugins = Some(plugins);
                }
            }
            Tab::Skills => {
                if self.skills.is_none() {
                    let skills = cx.new(|cx| skills::Skills::new(api, window, cx));
                    self.subscriptions
                        .push(cx.subscribe_in(&skills, window, Self::open_event));
                    self.skills = Some(skills);
                }
            }
            Tab::Projects => match &self.home {
                Some(home) => home.update(cx, |home, cx| home.reload(cx)),
                None => {
                    let home = cx.new(|cx| home::Home::new(api, window, cx));
                    self.subscriptions
                        .push(cx.subscribe_in(&home, window, Self::open_event));
                    self.home = Some(home);
                }
            },
            Tab::Assets => match &self.assets {
                Some(assets) => assets.update(cx, |assets, cx| assets.reload(cx)),
                None => {
                    let assets = cx.new(|cx| assets::Assets::new(api, window, cx));
                    self.subscriptions
                        .push(cx.subscribe_in(&assets, window, Self::open_event));
                    self.assets = Some(assets);
                }
            },
            Tab::Templates => {
                if self.templates.is_none() {
                    let templates = cx.new(|cx| templates::Templates::new(api, cx));
                    self.subscriptions
                        .push(cx.subscribe_in(&templates, window, Self::open_event));
                    self.templates = Some(templates);
                }
            }
            Tab::Settings => {
                let dirs = self.dirs.clone();
                self.settings = Some(cx.new(|cx| settings::Settings::new(api, dirs, window, cx)));
            }
            Tab::Interactive => match &self.interactive {
                Some(screen) => screen.update(cx, |screen, cx| screen.refresh(cx)),
                None => {
                    let screen = cx.new(|cx| interactive::Interactive::new(api, window, cx));
                    self.interactive = Some(screen);
                }
            },
            Tab::Adapt => match &self.adapt {
                Some(screen) => screen.update(cx, |screen, cx| screen.refresh(cx)),
                None => {
                    let screen = cx.new(|cx| adapt::Adapt::new(api, window, cx));
                    self.subscriptions
                        .push(cx.subscribe_in(&screen, window, Self::open_event));
                    self.adapt = Some(screen);
                }
            },
            Tab::Canvas => {
                if let Some(canvas) = &self.canvas {
                    canvas.update(cx, |canvas, cx| canvas.load_models(cx));
                }
            }
        }
        cx.notify();
    }

    fn open_event<T>(
        &mut self,
        _: &Entity<T>,
        event: &home::Event,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            home::Event::Open(project) => self.open(project.clone(), window, cx),
            home::Event::Templates => self.show(Tab::Templates, window, cx),
            home::Event::Projects => self.show(Tab::Projects, window, cx),
            home::Event::Skills => self.show(Tab::Skills, window, cx),
            home::Event::Ask(project, prompt) => {
                self.open(project.clone(), window, cx);
                self.tell_agent(prompt, None, window, cx);
            }
            home::Event::Draft(project, prompt, skill) => {
                self.open(project.clone(), window, cx);
                self.tell_agent(prompt, Some(skill), window, cx);
            }
        }
    }

    /// Sends the prompt, or only fills it in when it comes with a skill.
    fn tell_agent(
        &mut self,
        prompt: &str,
        skill: Option<&String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(canvas) = &self.canvas {
            canvas.update(cx, |canvas, cx| {
                canvas.tell_agent(prompt, skill.cloned(), window, cx);
            });
        }
    }

    fn open(&mut self, project: Project, window: &mut Window, cx: &mut Context<Self>) {
        let Some(api) = self.api() else {
            return;
        };
        let wanted = project.active_canvas_id.clone();
        let same = self.canvas.as_ref().is_some_and(|c| {
            let c = c.read(cx);
            c.project_id() == project.id && Some(c.canvas_id()) == wanted.as_deref()
        });
        if !same {
            if let Some(old) = &self.canvas {
                old.update(cx, |canvas, _| canvas.save_now());
            }
            let canvas = cx.new(|cx| canvas::CanvasScreen::new(api, project, window, cx));
            self.canvas_subscription = Some(cx.subscribe_in(
                &canvas,
                window,
                |this, _, event: &canvas::Event, window, cx| match event {
                    canvas::Event::Close => this.show(Tab::Projects, window, cx),
                    canvas::Event::Settings => this.show(Tab::Settings, window, cx),
                    canvas::Event::Switch(project) => this.open((**project).clone(), window, cx),
                },
            ));
            self.canvas = Some(canvas);
        }
        self.show(Tab::Canvas, window, cx);
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut items = vec![
            (Tab::Start, "Home", "house"),
            (Tab::Projects, "Projects", "folder"),
            (Tab::Assets, "Assets", "images"),
            (Tab::Interactive, "Interactive", "gamepad-2"),
            (Tab::Adapt, "Adaptation", "drama"),
            (Tab::Apps, "Connect apps", "plug"),
            (Tab::Plugins, "Plugins", "puzzle"),
            (Tab::Templates, "Templates", "layout-template"),
            (Tab::Skills, "Skills", "sparkles"),
        ];
        if self.canvas.is_some() {
            items.insert(0, (Tab::Canvas, "Current canvas", "workflow"));
        }
        let item = |tab: Tab, label: &'static str, icon: &str, cx: &mut Context<Self>| {
            let on = self.tab == tab;
            div()
                .id(label)
                .flex()
                .items_center()
                .gap_3()
                .px_3()
                .py_2()
                .rounded(px(8.))
                .cursor_pointer()
                .text_sm()
                .bg(if on { rgb(ACTIVE) } else { rgba(0) })
                .text_color(rgb(if on { TEXT } else { MUTED }))
                .hover(|style| style.bg(rgb(ACTIVE)))
                .child(theme::icon(icon))
                .child(crate::ui::theme::shared(label))
                .on_click(cx.listener(move |this, _, window, cx| this.show(tab, window, cx)))
        };
        let nav: Vec<_> = items
            .into_iter()
            .map(|(tab, label, icon)| item(tab, label, icon, cx))
            .collect();
        div()
            .w(px(212.))
            .flex_none()
            .h_full()
            .v_flex()
            .gap_1()
            .p_3()
            .border_r_1()
            .border_color(rgb(BORDER))
            .bg(rgb(0x161616))
            .children(nav)
            .child(div().flex_1())
            .child(item(Tab::Settings, "Settings", "settings", cx))
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Drawn by the app, so that it follows the theme.
        let bar = TitleBar::new().child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_sm()
                .font_bold()
                .child(theme::icon("circle-play"))
                .child("RustyVision"),
        );
        div()
            .size_full()
            .v_flex()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .font_family(cx.theme().font_family.clone())
            .child(bar)
            .child(div().flex_1().min_h_0().w_full().child(self.body(cx)))
    }
}

impl Shell {
    fn body(&mut self, cx: &mut Context<Self>) -> Div {
        let root = div()
            .size_full()
            .flex()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .font_family(cx.theme().font_family.clone())
            .text_size(cx.theme().font_size);
        match &self.server {
            Server::Starting => {
                return root
                    .items_center()
                    .justify_center()
                    .child(t("Starting RustyVision…"));
            }
            Server::Failed(error) => {
                return root
                    .v_flex()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .p_8()
                    .child(
                        div()
                            .text_xl()
                            .font_bold()
                            .child(t("RustyVision could not start")),
                    )
                    .child(div().child(error.clone()));
            }
            Server::Running(..) => {}
        }
        if self.tab == Tab::Canvas
            && let Some(canvas) = &self.canvas
        {
            return root.child(canvas.clone());
        }
        let screen = match self.tab {
            Tab::Start => self.start.clone().map(AnyView::from),
            Tab::Skills => self.skills.clone().map(AnyView::from),
            Tab::Apps => self.apps.clone().map(AnyView::from),
            Tab::Plugins => self.plugins.clone().map(AnyView::from),
            Tab::Projects => self.home.clone().map(AnyView::from),
            Tab::Assets => self.assets.clone().map(AnyView::from),
            Tab::Interactive => self.interactive.clone().map(AnyView::from),
            Tab::Adapt => self.adapt.clone().map(AnyView::from),
            Tab::Templates => self.templates.clone().map(AnyView::from),
            Tab::Settings => self.settings.clone().map(AnyView::from),
            Tab::Canvas => None,
        };
        root.child(self.sidebar(cx))
            .child(div().flex_1().min_w_0().h_full().children(screen))
    }
}
