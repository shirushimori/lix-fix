use gtk::prelude::*;
use gtk::{
    Box as GtkBox, DropDown, FlowBox, Label, ListBox, Orientation, PolicyType, ScrolledWindow,
    SearchEntry, StringList, TextBuffer, TextTag, TextView,
};
use libadwaita::prelude::*;
use libadwaita as adw;
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::num::NonZeroU16;
use std::os::fd::{FromRawFd, RawFd};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const AUTO_SCRIPTS_REPO: &str = "shirushimori/lix-fix";
const AUTO_SCRIPTS_DIR: &str = "auto-scripts";
const APP_ID: &str = "com.example.lixvix";
const PAGE_SIZE: usize = 10;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ScriptInfo {
    name: String,
    description: String,
    usage: String,
    tags: String,
    url: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    use_sudo: bool,
    #[serde(default)]
    content: String,
}

#[derive(Deserialize)]
struct GitDirEntry {
    name: String,
    download_url: String,
}

type ScriptResult = Result<Vec<ScriptInfo>, String>;

#[derive(Clone)]
struct AutoscriptState {
    store: Rc<std::cell::RefCell<Vec<ScriptInfo>>>,
    filtered: Rc<std::cell::RefCell<Vec<ScriptInfo>>>,
    rendered: Rc<Cell<usize>>,
    query: Rc<std::cell::RefCell<String>>,
    sudo_idx: Rc<Cell<u32>>,
    tag_filter: Rc<std::cell::RefCell<Option<String>>>,
    tags_items: Rc<std::cell::RefCell<Vec<String>>>,
    tags_dd: gtk::DropDown,
    nav: adw::NavigationView,
    content_stack: gtk::Stack,
    empty_state: adw::StatusPage,
    empty_clear: gtk::Button,
}

fn main() -> glib::ExitCode {
    gio::resources_register_include!("icons.gresource")
        .expect("failed to register icon resources");

    let app = adw::Application::builder()
        .application_id(APP_ID)
        .build();

    app.connect_activate(build_ui);

    app.run()
}

const SIDEBAR_HOME: u32 = 0;
const SIDEBAR_AUTOSCRIPTS: u32 = 1;
const SIDEBAR_APPS: u32 = 2;
const SIDEBAR_COMMUNITY: u32 = 3;
const SIDEBAR_ABOUT: u32 = 4;

fn sidebar_page_name(index: u32) -> Option<&'static str> {
    match index {
        SIDEBAR_HOME => Some("home"),
        SIDEBAR_AUTOSCRIPTS => Some("autoscripts"),
        SIDEBAR_APPS => Some("apps"),
        SIDEBAR_COMMUNITY => Some("community"),
        SIDEBAR_ABOUT => Some("about"),
        _ => None,
    }
}

fn page_title(name: &str) -> &'static str {
    match name {
        "home" => "Home",
        "autoscripts" => "AutoScripts",
        "apps" => "Apps",
        "community" => "Community Things",
        "about" => "About",
        _ => "LixVix",
    }
}

fn app_icon(pixel_size: i32) -> gtk::Image {
    gtk::Image::builder()
        .icon_name(APP_ID)
        .pixel_size(pixel_size)
        .build()
}

fn make_about_page() -> GtkBox {
    let page = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .hexpand(true)
        .vexpand(true)
        .build();

    let scroller = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .hexpand(true)
        .vexpand(true)
        .build();

    let clamp = adw::Clamp::builder()
        .maximum_size(560)
        .tightening_threshold(440)
        .hexpand(true)
        .vexpand(true)
        .build();

    let content = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(10)
        .margin_top(48)
        .margin_bottom(40)
        .margin_start(24)
        .margin_end(24)
        .build();

    let icon = app_icon(96);
    icon.set_halign(gtk::Align::Center);
    let name = Label::builder()
        .label("LixVix")
        .css_classes(vec!["title-1"])
        .halign(gtk::Align::Center)
        .build();
    let tagline = Label::builder()
        .label("Browse, bookmark and run commentary-driven auto-scripts — with a terminal built right in.")
        .css_classes(vec!["dim-label"])
        .halign(gtk::Align::Center)
        .justify(gtk::Justification::Center)
        .wrap(true)
        .build();
    let version = Label::builder()
        .label(format!(
            "Version {} · Rust · GTK 4 · Libadwaita",
            env!("CARGO_PKG_VERSION")
        ))
        .css_classes(vec!["caption", "dim-label"])
        .halign(gtk::Align::Center)
        .build();

    let features = ListBox::new();
    features.set_selection_mode(gtk::SelectionMode::None);
    features.add_css_class("boxed-list");
    features.set_margin_top(20);
    for (icon_name, title, subtitle) in [
        (
            "utilities-terminal-symbolic",
            "Discover AutoScripts",
            "Search, filter and read what each script does before you run it.",
        ),
        (
            "media-playback-start-symbolic",
            "Run safely in place",
            "The integrated terminal handles y/n prompts and sudo passwords without leaving the app.",
        ),
        (
            "starred-symbolic",
            "Keep favourites close",
            "Bookmark scripts and jump back into recent runs from Home.",
        ),
    ] {
        let row = adw::ActionRow::builder()
            .title(title)
            .subtitle(subtitle)
            .build();
        row.set_activatable(false);
        let row_icon = gtk::Image::from_icon_name(icon_name);
        row_icon.set_pixel_size(20);
        row_icon.add_css_class("dim-label");
        row.add_prefix(&row_icon);
        features.append(&row);
    }

    let credit = Label::builder()
        .label("App icon: yet-another-monochrome-icon-set (YAMIS)")
        .css_classes(vec!["caption", "dim-label"])
        .halign(gtk::Align::Center)
        .justify(gtk::Justification::Center)
        .wrap(true)
        .margin_top(12)
        .build();

    content.append(&icon);
    content.append(&name);
    content.append(&tagline);
    content.append(&version);
    content.append(&features);
    content.append(&credit);

    clamp.set_child(Some(&content));
    scroller.set_child(Some(&clamp));
    page.append(&scroller);
    page
}

fn make_sidebar() -> adw::Sidebar {
    let sidebar = adw::Sidebar::new();
    sidebar.set_mode(adw::SidebarMode::Sidebar);

    let library = adw::SidebarSection::new();
    library.set_title(Some("Library"));
    library.append(
        adw::SidebarItem::builder()
            .title("Home")
            .icon_name("go-home-symbolic")
            .build(),
    );
    library.append(
        adw::SidebarItem::builder()
            .title("AutoScripts")
            .icon_name("utilities-terminal-symbolic")
            .build(),
    );
    sidebar.append(library);

    let discover = adw::SidebarSection::new();
    discover.set_title(Some("Discover"));
    discover.append(
        adw::SidebarItem::builder()
            .title("Apps")
            .icon_name("applications-utilities-symbolic")
            .build(),
    );
    discover.append(
        adw::SidebarItem::builder()
            .title("Community Things")
            .icon_name("system-users-symbolic")
            .build(),
    );
    sidebar.append(discover);

    let about = adw::SidebarSection::new();
    about.append(
        adw::SidebarItem::builder()
            .title("About LixVix")
            .icon_name("help-about-symbolic")
            .build(),
    );
    sidebar.append(about);

    sidebar.set_selected(SIDEBAR_HOME);
    sidebar
}

fn make_placeholder_page(
    icon_name: &str,
    title: &str,
    description: &str,
    stack: adw::ViewStack,
    sidebar: adw::Sidebar,
    nav: adw::NavigationView,
) -> GtkBox {
    let page = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .hexpand(true)
        .vexpand(true)
        .build();

    let status = adw::StatusPage::builder()
        .icon_name(icon_name)
        .title(title)
        .description(description)
        .build();

    let action = gtk::Button::builder()
        .label("Explore AutoScripts")
        .css_classes(vec!["pill", "suggested-action"])
        .halign(gtk::Align::Center)
        .build();
    action.connect_clicked(move |_| {
        stack.set_visible_child_name("autoscripts");
        sidebar.set_selected(SIDEBAR_AUTOSCRIPTS);
        let _ = nav.pop_to_tag("root");
    });
    status.set_child(Some(&action));

    page.append(&status);
    page
}

fn sync_sidebar_back_button(button: &gtk::Button, split: &adw::NavigationSplitView) {
    button.set_visible(split.is_collapsed() && split.shows_content());
}

fn build_ui(app: &adw::Application) {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(
        ".terminal-pane { background-color: #181825; }
         .terminal-header { border-bottom: 1px solid alpha(currentColor, 0.12); }
         textview.terminal-view {
             background-color: #1e1e2e;
             color: #cdd6f4;
             padding: 10px;
         }
         textview.terminal-view > text {
             background-color: #1e1e2e;
             color: #cdd6f4;
         }
         textview.terminal-view:focus {
             outline: none;
         }
         .code-block {
             background-color: alpha(currentColor, 0.06);
             border-radius: 12px;
             padding: 12px 14px;
         }
         button.script-card {
             padding: 0;
         }",
    );
    gtk::style_context_add_provider_for_display(
        &gtk::gdk::Display::default().unwrap(),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

    gtk::IconTheme::for_display(&gtk::gdk::Display::default().unwrap())
        .add_resource_path("/com/example/lixvix/icons");

    let nav = adw::NavigationView::new();
    let main_stack = adw::ViewStack::new();
    let sidebar = make_sidebar();

    let home = make_home_page(nav.clone(), main_stack.clone(), sidebar.clone());
    let autoscripts = make_autoscripts_page(nav.clone());
    let apps = make_placeholder_page(
        "applications-utilities-symbolic",
        "Apps are on the way",
        "Install and manage desktop apps from the same place. Until then, AutoScripts is ready to use.",
        main_stack.clone(),
        sidebar.clone(),
        nav.clone(),
    );
    let community = make_placeholder_page(
        "system-users-symbolic",
        "Community things, coming soon",
        "Share your own scripts and discover what others are building. This space is reserved for community contributions.",
        main_stack.clone(),
        sidebar.clone(),
        nav.clone(),
    );
    let about = make_about_page();

    main_stack.add_titled_with_icon(&home, Some("home"), "Home", "go-home-symbolic");
    main_stack.add_titled_with_icon(
        &autoscripts,
        Some("autoscripts"),
        "AutoScripts",
        "utilities-terminal-symbolic",
    );
    main_stack.add_titled_with_icon(
        &apps,
        Some("apps"),
        "Apps",
        "applications-utilities-symbolic",
    );
    main_stack.add_titled_with_icon(
        &community,
        Some("community"),
        "Community Things",
        "system-users-symbolic",
    );
    main_stack.add_titled_with_icon(&about, Some("about"), "About", "help-about-symbolic");
    main_stack.set_visible_child_name("home");

    let title_widget = adw::WindowTitle::new("Home", "LixVix");
    {
        let title_widget = title_widget.clone();
        main_stack.connect_visible_child_name_notify(move |stack| {
            let name = stack
                .visible_child_name()
                .map(|s| s.to_string())
                .unwrap_or_else(|| "home".to_string());
            title_widget.set_title(page_title(&name));
        });
    }

    let back_to_sidebar = gtk::Button::builder()
        .icon_name("go-previous-symbolic")
        .tooltip_text("Show navigation")
        .visible(false)
        .build();
    let header = adw::HeaderBar::builder()
        .title_widget(&title_widget)
        .build();
    header.pack_start(&back_to_sidebar);

    let root_toolbar = adw::ToolbarView::builder()
        .content(&main_stack)
        .build();
    root_toolbar.add_top_bar(&header);

    let root_page = adw::NavigationPage::builder()
        .title("LixVix")
        .tag("root")
        .child(&root_toolbar)
        .build();
    nav.add(&root_page);

    let sidebar_title = adw::WindowTitle::new("LixVix", "");
    let sidebar_header = adw::HeaderBar::builder()
        .title_widget(&sidebar_title)
        .build();
    let sidebar_toolbar = adw::ToolbarView::builder().content(&sidebar).build();
    sidebar_toolbar.add_top_bar(&sidebar_header);
    let sidebar_page = adw::NavigationPage::builder()
        .title("LixVix")
        .child(&sidebar_toolbar)
        .build();

    let content_page = adw::NavigationPage::builder()
        .title("LixVix")
        .child(&nav)
        .build();

    let split = adw::NavigationSplitView::new();
    split.set_sidebar(Some(&sidebar_page));
    split.set_content(Some(&content_page));
    split.set_min_sidebar_width(200.0);
    split.set_max_sidebar_width(280.0);
    split.set_sidebar_width_fraction(0.23);

    {
        let stack = main_stack.clone();
        let nav = nav.clone();
        let split = split.clone();
        sidebar.connect_activated(move |sidebar, index| {
            if let Some(name) = sidebar_page_name(index) {
                stack.set_visible_child_name(name);
                let _ = nav.pop_to_tag("root");
                sidebar.set_selected(index);
                if split.is_collapsed() {
                    split.set_show_content(true);
                }
            }
        });
    }

    {
        let split = split.clone();
        back_to_sidebar.connect_clicked(move |_| split.set_show_content(false));
    }

    {
        let button = back_to_sidebar.clone();
        split.connect_collapsed_notify(move |split| {
            sync_sidebar_back_button(&button, split);
        });
    }

    {
        let button = back_to_sidebar.clone();
        split.connect_show_content_notify(move |split| {
            sync_sidebar_back_button(&button, split);
        });
    }
    sync_sidebar_back_button(&back_to_sidebar, &split);

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("LixVix")
        .default_width(1120)
        .default_height(720)
        .content(&split)
        .build();

    window.set_icon_name(Some(APP_ID));
    window.present();
}

fn make_autoscripts_page(nav: adw::NavigationView) -> GtkBox {
    let page = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .hexpand(true)
        .vexpand(true)
        .build();

    let clamp = adw::Clamp::builder()
        .maximum_size(1080)
        .tightening_threshold(720)
        .hexpand(true)
        .vexpand(true)
        .build();

    let content = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(12)
        .margin_top(20)
        .margin_bottom(20)
        .margin_start(24)
        .margin_end(24)
        .vexpand(true)
        .build();

    let hint = Label::builder()
        .label(format!(
            "Scripts are loaded from github.com/{AUTO_SCRIPTS_REPO}/{AUTO_SCRIPTS_DIR}. Each script's leading comments describe what it does and whether it needs sudo."
        ))
        .css_classes(vec!["dim-label"])
        .halign(gtk::Align::Start)
        .xalign(0.0)
        .hexpand(true)
        .wrap(true)
        .build();

    let info_button = gtk::Button::builder()
        .icon_name("help-about-symbolic")
        .css_classes(vec!["flat"])
        .tooltip_text("Show the expected comment format")
        .valign(gtk::Align::Start)
        .build();

    let template_label = Label::builder()
        .label(SCRIPT_TEMPLATE)
        .css_classes(vec!["monospace"])
        .halign(gtk::Align::Start)
        .selectable(true)
        .wrap(true)
        .build();
    let template_pad = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(16)
        .margin_end(16)
        .build();
    template_pad.append(&template_label);

    let popover = gtk::Popover::builder()
        .child(&template_pad)
        .build();
    popover.set_parent(&info_button);
    info_button.connect_clicked(move |_| popover.popup());

    let hint_row = GtkBox::builder()
        .orientation(Orientation::Horizontal)
        .spacing(6)
        .build();
    hint_row.append(&hint);
    hint_row.append(&info_button);

    let status = Label::builder()
        .label("Loading scripts…")
        .css_classes(vec!["dim-label"])
        .halign(gtk::Align::Start)
        .wrap(true)
        .build();

    // --- search + filters --------------------------------------------------

    let search = SearchEntry::builder()
        .placeholder_text("Search scripts by name, tag, or description…")
        .hexpand(true)
        .build();

    let sudo_model = StringList::new(&["All scripts", "Requires sudo", "No sudo"]);
    let sudo_dd = DropDown::builder()
        .model(&sudo_model)
        .selected(0)
        .tooltip_text("Filter by sudo requirement")
        .build();

    let tags_model_init = StringList::new(&["All tags"]);
    let tags_dd = DropDown::builder()
        .model(&tags_model_init)
        .selected(0)
        .tooltip_text("Filter by tag")
        .build();

    let filter_row = GtkBox::builder()
        .orientation(Orientation::Horizontal)
        .spacing(8)
        .build();
    filter_row.append(&sudo_dd);
    filter_row.append(&tags_dd);

    // --- cards --------------------------------------------------------------

    let flow = FlowBox::new();
    flow.set_min_children_per_line(1);
    flow.set_max_children_per_line(2);
    flow.set_homogeneous(true);
    flow.set_row_spacing(12);
    flow.set_column_spacing(12);
    flow.set_selection_mode(gtk::SelectionMode::None);
    flow.set_valign(gtk::Align::Start);

    let scroller = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vexpand(true)
        .hexpand(true)
        .build();
    scroller.set_child(Some(&flow));

    let empty_clear = gtk::Button::builder()
        .label("Clear Filters")
        .css_classes(vec!["pill"])
        .halign(gtk::Align::Center)
        .build();
    let empty_state = adw::StatusPage::builder()
        .icon_name("system-search-symbolic")
        .title("No matching scripts")
        .description("Try a different search term or clear the filters.")
        .child(&empty_clear)
        .build();

    let content_stack = gtk::Stack::new();
    content_stack.set_hexpand(true);
    content_stack.set_vexpand(true);
    content_stack.add_named(&scroller, Some("cards"));
    content_stack.add_named(&empty_state, Some("empty"));
    content_stack.set_visible_child_name("cards");

    let load_more = gtk::Button::builder()
        .label("Show more…")
        .css_classes(vec!["pill"])
        .halign(gtk::Align::Center)
        .visible(false)
        .build();

    // --- state --------------------------------------------------------------

    let state = AutoscriptState {
        store: Rc::new(std::cell::RefCell::new(Vec::new())),
        filtered: Rc::new(std::cell::RefCell::new(Vec::new())),
        rendered: Rc::new(Cell::new(0)),
        query: Rc::new(std::cell::RefCell::new(String::new())),
        sudo_idx: Rc::new(Cell::new(0)),
        tag_filter: Rc::new(std::cell::RefCell::new(None)),
        tags_items: Rc::new(std::cell::RefCell::new(vec!["All tags".to_string()])),
        tags_dd: tags_dd.clone(),
        nav: nav.clone(),
        content_stack: content_stack.clone(),
        empty_state: empty_state.clone(),
        empty_clear: empty_clear.clone(),
    };

    // --- signal wiring ------------------------------------------------------

    {
        let flow = flow.clone();
        let state = state.clone();
        let load_more = load_more.clone();
        let status = status.clone();
        search.connect_search_changed(move |entry| {
            *state.query.borrow_mut() = entry.text().to_string();
            apply_filters_and_render(&flow, &state, &load_more, &status);
        });
    }

    {
        let flow = flow.clone();
        let state = state.clone();
        let load_more = load_more.clone();
        let status = status.clone();
        sudo_dd.connect_selected_notify(move |dd| {
            state.sudo_idx.set(dd.selected());
            apply_filters_and_render(&flow, &state, &load_more, &status);
        });
    }

    {
        let flow = flow.clone();
        let state = state.clone();
        let load_more = load_more.clone();
        let status = status.clone();
        let dd = tags_dd.clone();
        tags_dd.connect_selected_notify(move |_| {
            let idx = dd.selected() as usize;
            *state.tag_filter.borrow_mut() = if idx == 0 {
                None
            } else {
                state.tags_items.borrow().get(idx).cloned()
            };
            apply_filters_and_render(&flow, &state, &load_more, &status);
        });
    }

    {
        let flow = flow.clone();
        let state = state.clone();
        let status = status.clone();
        let load_more_btn = load_more.clone();
        load_more.clone().connect_clicked(move |_| {
            let more = append_more_scripts(&flow, &state, &state.rendered);
            update_status(&status, &state.filtered, &state.rendered);
            if more {
                load_more_btn.set_visible(true);
            } else {
                load_more_btn.set_visible(false);
            }
        });
    }

    {
        let flow = flow.clone();
        let state = state.clone();
        let load_more = load_more.clone();
        let status = status.clone();
        let clear_search = search.clone();
        let clear_sudo = sudo_dd.clone();
        let clear_tags = tags_dd.clone();
        empty_clear.clone().connect_clicked(move |_| {
            clear_search.set_text("");
            clear_sudo.set_selected(0);
            clear_tags.set_selected(0);
            *state.query.borrow_mut() = String::new();
            state.sudo_idx.set(0);
            *state.tag_filter.borrow_mut() = None;
            apply_filters_and_render(&flow, &state, &load_more, &status);
        });
    }

    content.append(&hint_row);
    content.append(&search);
    content.append(&filter_row);
    content.append(&content_stack);
    content.append(&load_more);
    content.append(&status);
    clamp.set_child(Some(&content));
    page.append(&clamp);

    *state.store.borrow_mut() = load_cached_scripts();
    rebuild_tag_model(&state);
    apply_filters_and_render(&flow, &state, &load_more, &status);
    let has_cache = !state.store.borrow().is_empty();
    refresh_scripts(&flow, &state, &load_more, &status);
    if !has_cache {
        status.set_label("Loading scripts…");
    }

    page
}

fn make_home_page(
    nav: adw::NavigationView,
    stack: adw::ViewStack,
    sidebar: adw::Sidebar,
) -> GtkBox {
    let page = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .hexpand(true)
        .vexpand(true)
        .build();

    let scroller = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .hexpand(true)
        .vexpand(true)
        .build();

    let clamp = adw::Clamp::builder()
        .maximum_size(980)
        .tightening_threshold(640)
        .hexpand(true)
        .vexpand(true)
        .build();

    let content = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(20)
        .margin_top(28)
        .margin_bottom(32)
        .margin_start(24)
        .margin_end(24)
        .build();

    let hero = GtkBox::builder()
        .orientation(Orientation::Horizontal)
        .spacing(16)
        .build();
    let icon = app_icon(56);
    icon.set_valign(gtk::Align::Start);
    let hero_text = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(4)
        .hexpand(true)
        .build();
    let headline = Label::builder()
        .label("Your scripts, within reach.")
        .css_classes(vec!["title-1"])
        .halign(gtk::Align::Start)
        .xalign(0.0)
        .wrap(true)
        .build();
    let subtitle = Label::builder()
        .label("Browse, bookmark and run auto-scripts — with a built-in terminal for prompts and passwords.")
        .css_classes(vec!["dim-label"])
        .halign(gtk::Align::Start)
        .xalign(0.0)
        .wrap(true)
        .build();
    hero_text.append(&headline);
    hero_text.append(&subtitle);
    hero.append(&icon);
    hero.append(&hero_text);

    let browse_button = gtk::Button::builder()
        .css_classes(vec!["suggested-action"])
        .halign(gtk::Align::Start)
        .build();
    let browse_content = adw::ButtonContent::builder()
        .icon_name("utilities-terminal-symbolic")
        .label("Browse AutoScripts")
        .build();
    browse_button.set_child(Some(&browse_content));
    {
        let stack = stack.clone();
        let sidebar = sidebar.clone();
        let nav = nav.clone();
        browse_button.connect_clicked(move |_| {
            stack.set_visible_child_name("autoscripts");
            sidebar.set_selected(SIDEBAR_AUTOSCRIPTS);
            let _ = nav.pop_to_tag("root");
        });
    }

    let columns = GtkBox::builder()
        .orientation(Orientation::Horizontal)
        .spacing(18)
        .homogeneous(true)
        .build();

    let recent_box = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(8)
        .hexpand(true)
        .build();
    let recent_header = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(2)
        .build();
    let recent_title = Label::builder()
        .label("Recent scripts")
        .css_classes(vec!["heading"])
        .halign(gtk::Align::Start)
        .build();
    let recent_caption = Label::builder()
        .label("Pick up where you left off")
        .css_classes(vec!["caption", "dim-label"])
        .halign(gtk::Align::Start)
        .build();
    recent_header.append(&recent_title);
    recent_header.append(&recent_caption);
    let recent_list = ListBox::new();
    recent_list.set_selection_mode(gtk::SelectionMode::None);
    recent_list.add_css_class("boxed-list");
    recent_box.append(&recent_header);
    recent_box.append(&recent_list);

    let recents_store: Rc<std::cell::RefCell<Vec<ScriptInfo>>> =
        Rc::new(std::cell::RefCell::new(Vec::new()));
    let recents_rendered: Rc<Cell<usize>> = Rc::new(Cell::new(0));
    let recent_more = adw::ActionRow::builder().title("Show more…").build();
    recent_more.set_activatable(true);
    recent_more.set_visible(false);
    {
        let list = recent_list.clone();
        let store = Rc::clone(&recents_store);
        let rendered = Rc::clone(&recents_rendered);
        let row = recent_more.clone();
        let nav = nav.clone();
        recent_more.connect_activated(move |_| {
            append_list_more(&list, &store, &nav, &rendered, &row);
        });
    }

    let bookmarks_box = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(8)
        .hexpand(true)
        .build();
    let bookmarks_header = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(2)
        .build();
    let bookmarks_title = Label::builder()
        .label("Bookmarked")
        .css_classes(vec!["heading"])
        .halign(gtk::Align::Start)
        .build();
    let bookmarks_caption = Label::builder()
        .label("Saved for later")
        .css_classes(vec!["caption", "dim-label"])
        .halign(gtk::Align::Start)
        .build();
    bookmarks_header.append(&bookmarks_title);
    bookmarks_header.append(&bookmarks_caption);
    let bookmarks_list = ListBox::new();
    bookmarks_list.set_selection_mode(gtk::SelectionMode::None);
    bookmarks_list.add_css_class("boxed-list");
    bookmarks_box.append(&bookmarks_header);
    bookmarks_box.append(&bookmarks_list);

    let bookmarks_store: Rc<std::cell::RefCell<Vec<ScriptInfo>>> =
        Rc::new(std::cell::RefCell::new(Vec::new()));
    let bookmarks_rendered: Rc<Cell<usize>> = Rc::new(Cell::new(0));
    let bookmark_more = adw::ActionRow::builder().title("Show more…").build();
    bookmark_more.set_activatable(true);
    bookmark_more.set_visible(false);
    {
        let list = bookmarks_list.clone();
        let store = Rc::clone(&bookmarks_store);
        let rendered = Rc::clone(&bookmarks_rendered);
        let row = bookmark_more.clone();
        let nav = nav.clone();
        bookmark_more.connect_activated(move |_| {
            append_list_more(&list, &store, &nav, &rendered, &row);
        });
    }

    columns.append(&recent_box);
    columns.append(&bookmarks_box);
    content.append(&hero);
    content.append(&browse_button);
    content.append(&columns);

    let recents = recent_list.clone();
    let bookmarks = bookmarks_list.clone();
    let nav_list = nav.clone();
    let map_recents_store = Rc::clone(&recents_store);
    let map_recents_rendered = Rc::clone(&recents_rendered);
    let map_recent_more = recent_more.clone();
    let map_bookmarks_store = Rc::clone(&bookmarks_store);
    let map_bookmarks_rendered = Rc::clone(&bookmarks_rendered);
    let map_bookmark_more = bookmark_more.clone();
    content.connect_map(move |_| {
        let recent = load_recent_scripts();
        *map_recents_store.borrow_mut() = recent.clone();
        fill_list(
            &recents,
            &recent,
            &nav_list,
            &map_recents_rendered,
            &map_recent_more,
            "No recent scripts yet",
            "Run a script and it will show up here.",
        );
        let bookmarked = load_bookmarked_scripts();
        *map_bookmarks_store.borrow_mut() = bookmarked.clone();
        fill_list(
            &bookmarks,
            &bookmarked,
            &nav_list,
            &map_bookmarks_rendered,
            &map_bookmark_more,
            "Nothing bookmarked yet",
            "Open a script and tap Bookmark to keep it handy.",
        );
    });

    let recent = load_recent_scripts();
    *recents_store.borrow_mut() = recent.clone();
    fill_list(
        &recent_list,
        &recent,
        &nav,
        &recents_rendered,
        &recent_more,
        "No recent scripts yet",
        "Run a script and it will show up here.",
    );
    let bookmarked = load_bookmarked_scripts();
    *bookmarks_store.borrow_mut() = bookmarked.clone();
    fill_list(
        &bookmarks_list,
        &bookmarked,
        &nav,
        &bookmarks_rendered,
        &bookmark_more,
        "Nothing bookmarked yet",
        "Open a script and tap Bookmark to keep it handy.",
    );

    clamp.set_child(Some(&content));
    scroller.set_child(Some(&clamp));
    page.append(&scroller);
    page
}

fn push_script_detail(nav: &adw::NavigationView, script: &ScriptInfo) {
    let detail = build_detail_page(script.clone());
    let page = adw::NavigationPage::builder()
        .title(&script.name)
        .child(&detail)
        .build();
    nav.push(&page);
}

fn chip_label(text: &str) -> Label {
    Label::builder()
        .label(text)
        .css_classes(vec!["tag"])
        .build()
}

fn build_detail_page(script: ScriptInfo) -> GtkBox {
    let detail_title = adw::WindowTitle::new(&script.name, "AutoScripts");
    let header = adw::HeaderBar::builder()
        .show_back_button(true)
        .title_widget(&detail_title)
        .build();

    let chips = adw::WrapBox::new();
    chips.set_child_spacing(6);
    chips.set_line_spacing(6);
    chips.append(&chip_label(if script.use_sudo {
        "Requires sudo"
    } else {
        "No sudo needed"
    }));
    if !script.version.is_empty() {
        chips.append(&chip_label(&format!("v{}", script.version)));
    }
    if !script.author.is_empty() {
        chips.append(&chip_label(&format!("by {}", script.author)));
    }
    for tag in script
        .tags
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        chips.append(&chip_label(tag));
    }

    let description_text = if script.description.trim().is_empty() {
        "No description provided."
    } else {
        script.description.as_str()
    };
    let description = Label::builder()
        .label(description_text)
        .css_classes(vec!["body"])
        .halign(gtk::Align::Start)
        .wrap(true)
        .xalign(0.0)
        .build();

    let usage_block = if !script.usage.trim().is_empty() {
        let section = GtkBox::builder()
            .orientation(Orientation::Vertical)
            .spacing(6)
            .build();
        let usage_heading = Label::builder()
            .label("Usage")
            .css_classes(vec!["heading"])
            .halign(gtk::Align::Start)
            .build();
        let usage = Label::builder()
            .label(&script.usage)
            .css_classes(vec!["monospace"])
            .halign(gtk::Align::Start)
            .xalign(0.0)
            .selectable(true)
            .wrap(true)
            .build();
        let code_block = GtkBox::builder()
            .orientation(Orientation::Vertical)
            .hexpand(true)
            .css_classes(vec!["code-block"])
            .build();
        code_block.append(&usage);
        section.append(&usage_heading);
        section.append(&code_block);
        Some(section)
    } else {
        None
    };

    let source = Label::builder()
        .label(&script.content)
        .css_classes(vec!["monospace"])
        .halign(gtk::Align::Start)
        .xalign(0.0)
        .selectable(true)
        .wrap(true)
        .build();
    let source_pad = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .margin_start(12)
        .margin_end(12)
        .margin_bottom(12)
        .build();
    source_pad.append(&source);
    let source_row = adw::ExpanderRow::builder()
        .title("Script source")
        .subtitle("Full content as fetched")
        .build();
    source_row.add_row(&source_pad);
    let source_list = ListBox::new();
    source_list.set_selection_mode(gtk::SelectionMode::None);
    source_list.add_css_class("boxed-list");
    source_list.append(&source_row);

    let terminal_core = Rc::new(RefCell::new(TerminalCore::new(80, 24)));
    let terminal_destroyed = Rc::new(Cell::new(false));
    let terminal_toggle = gtk::ToggleButton::builder()
        .tooltip_text("Show or hide the integrated terminal")
        .build();
    let terminal_toggle_content = adw::ButtonContent::builder()
        .icon_name("utilities-terminal-symbolic")
        .label("Terminal")
        .build();
    terminal_toggle.set_child(Some(&terminal_toggle_content));
    let (terminal_pane, terminal_widgets) = build_terminal_pane(
        Rc::clone(&terminal_core),
        Rc::clone(&terminal_destroyed),
        terminal_toggle.clone(),
    );

    let run_button = gtk::Button::builder()
        .css_classes(vec!["suggested-action"])
        .tooltip_text("Run this script in the integrated terminal")
        .build();
    let run_content = adw::ButtonContent::builder()
        .icon_name("media-playback-start-symbolic")
        .label("Run Script")
        .build();
    run_button.set_child(Some(&run_content));
    run_button.set_sensitive(!script.content.is_empty());
    let running = script.clone();
    let run_core = Rc::clone(&terminal_core);
    let run_widgets = terminal_widgets.clone();
    let run_toggle = terminal_toggle.clone();
    run_button.connect_clicked(move |_| {
        if running.content.is_empty() {
            return;
        }
        if !run_toggle.is_active() {
            run_toggle.set_active(true);
        }
        start_terminal_script(&run_core, &run_widgets, &running);
        run_widgets.text_view.grab_focus();
    });

    let open_button = gtk::Button::builder()
        .css_classes(vec!["flat"])
        .tooltip_text("Open the script on GitHub")
        .build();
    let open_content = adw::ButtonContent::builder()
        .icon_name("web-browser-symbolic")
        .label("Open Source")
        .build();
    open_button.set_child(Some(&open_content));
    let open_url = script.url.clone();
    open_button.connect_clicked(move |_| {
        let _ = gio::AppInfo::launch_default_for_uri(&open_url, None::<&gio::AppLaunchContext>);
    });

    let copy_button = gtk::Button::builder()
        .css_classes(vec!["flat"])
        .tooltip_text("Copy the full script to the clipboard")
        .build();
    let copy_content_widget = adw::ButtonContent::builder()
        .icon_name("edit-copy-symbolic")
        .label("Copy Source")
        .build();
    copy_button.set_child(Some(&copy_content_widget));
    let copy_content = script.content.clone();
    copy_button.connect_clicked(move |btn| {
        let display = btn.display();
        display.clipboard().set_text(&copy_content);
    });

    let bookmarked = load_bookmarks().contains(&script.name);
    let bookmark_button = gtk::ToggleButton::builder()
        .active(bookmarked)
        .tooltip_text(if bookmarked {
            "Remove from bookmarks"
        } else {
            "Save this script to your bookmarks"
        })
        .build();
    let bookmark_content = adw::ButtonContent::builder()
        .icon_name(if bookmarked {
            "starred-symbolic"
        } else {
            "non-starred-symbolic"
        })
        .label(if bookmarked {
            "Bookmarked"
        } else {
            "Bookmark"
        })
        .build();
    bookmark_button.set_child(Some(&bookmark_content));
    let bookmark_name = script.name.clone();
    let bookmark_content_toggle = bookmark_content.clone();
    bookmark_button.connect_toggled(move |btn| {
        let now = toggle_bookmark(&bookmark_name);
        bookmark_content_toggle.set_icon_name(if now {
            "starred-symbolic"
        } else {
            "non-starred-symbolic"
        });
        bookmark_content_toggle.set_label(if now { "Bookmarked" } else { "Bookmark" });
        btn.set_tooltip_text(Some(if now {
            "Remove from bookmarks"
        } else {
            "Save this script to your bookmarks"
        }));
    });

    let actions = adw::WrapBox::new();
    actions.set_child_spacing(8);
    actions.set_line_spacing(8);
    actions.append(&run_button);
    actions.append(&terminal_toggle);
    actions.append(&bookmark_button);
    actions.append(&open_button);
    actions.append(&copy_button);

    let hint = Label::builder()
        .label("Run Script opens the integrated terminal — type y/n answers or sudo passwords right there.")
        .css_classes(vec!["caption", "dim-label"])
        .halign(gtk::Align::Start)
        .xalign(0.0)
        .wrap(true)
        .build();

    let body = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(14)
        .margin_top(20)
        .margin_bottom(32)
        .margin_start(24)
        .margin_end(24)
        .build();

    body.append(&description);
    body.append(&chips);
    body.append(&actions);
    body.append(&hint);
    if let Some(section) = usage_block {
        body.append(&section);
    }
    body.append(&source_list);

    let scroller = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vexpand(true)
        .hexpand(true)
        .build();
    let clamp = adw::Clamp::builder()
        .maximum_size(760)
        .tightening_threshold(520)
        .hexpand(true)
        .build();
    clamp.set_child(Some(&body));
    scroller.set_child(Some(&clamp));

    terminal_pane.set_visible(false);
    terminal_pane.set_size_request(340, -1);

    let paned = gtk::Paned::builder()
        .orientation(Orientation::Horizontal)
        .start_child(&scroller)
        .end_child(&terminal_pane)
        .position(560)
        .build();
    paned.set_wide_handle(true);
    paned.set_resize_start_child(true);
    paned.set_shrink_start_child(false);
    paned.set_shrink_end_child(false);

    {
        let paned = paned.clone();
        let pane = terminal_pane.clone();
        let widgets = terminal_widgets.clone();
        let toggle_content = terminal_toggle_content.clone();
        terminal_toggle.connect_toggled(move |btn| {
            let show = btn.is_active();
            pane.set_visible(show);
            toggle_content.set_label(if show { "Hide Terminal" } else { "Terminal" });
            if show {
                let width = paned.width();
                if width > 700 {
                    paned.set_position((width as f64 * 0.55) as i32);
                }
                widgets.text_view.grab_focus();
            }
        });
    }

    let toolbar = adw::ToolbarView::builder()
        .content(&paned)
        .build();
    toolbar.add_top_bar(&header);

    {
        let core = Rc::clone(&terminal_core);
        let destroyed = Rc::clone(&terminal_destroyed);
        toolbar.connect_destroy(move |_| {
            destroyed.set(true);
            core.borrow_mut().dispose();
        });
    }

    let outer = GtkBox::builder().orientation(Orientation::Vertical).build();
    outer.append(&toolbar);
    outer
}

// --- integrated terminal ----------------------------------------------------

const TERMINAL_SCROLLBACK: usize = 2000;
const TERMINAL_RENDER_SCROLLBACK: usize = 200;

enum TermEvent {
    Output(Vec<u8>),
    Eof,
    Exited(ExitInfo),
}

#[derive(Clone, Copy)]
struct ExitInfo {
    code: Option<i32>,
    signal: Option<i32>,
}

struct SessionHandle {
    master_fd: RawFd,
    pid: libc::pid_t,
    exited: Arc<AtomicBool>,
}

impl SessionHandle {
    fn write(&mut self, mut bytes: &[u8]) {
        if self.master_fd < 0 {
            return;
        }
        while !bytes.is_empty() {
            let written = unsafe {
                libc::write(
                    self.master_fd,
                    bytes.as_ptr() as *const libc::c_void,
                    bytes.len(),
                )
            };
            if written > 0 {
                bytes = &bytes[written as usize..];
            } else if written < 0 {
                if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                break;
            } else {
                break;
            }
        }
    }

    fn resize(&self, cols: u16, rows: u16) {
        if self.master_fd < 0 {
            return;
        }
        let size = libc::winsize {
            ws_row: rows,
            ws_col: cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        unsafe {
            libc::ioctl(self.master_fd, libc::TIOCSWINSZ as _, &size);
        }
    }

    fn close_fd(&mut self) {
        if self.master_fd >= 0 {
            unsafe {
                libc::close(self.master_fd);
            }
            self.master_fd = -1;
        }
    }

    fn terminate(&mut self) {
        let pid = self.pid;
        if pid > 0 && !self.exited.load(Ordering::SeqCst) {
            unsafe {
                libc::kill(-pid, libc::SIGTERM);
                libc::kill(pid, libc::SIGTERM);
            }
            let exited = Arc::clone(&self.exited);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(800));
                if !exited.load(Ordering::SeqCst) {
                    unsafe {
                        libc::kill(-pid, libc::SIGKILL);
                        libc::kill(pid, libc::SIGKILL);
                    }
                }
            });
        }
        self.close_fd();
    }

    fn force_kill(&mut self) {
        let pid = self.pid;
        if pid > 0 && !self.exited.load(Ordering::SeqCst) {
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
                libc::kill(pid, libc::SIGKILL);
            }
        }
        self.close_fd();
    }
}

impl Drop for SessionHandle {
    fn drop(&mut self) {
        self.close_fd();
    }
}

fn spawn_pty(
    command: &str,
    cols: u16,
    rows: u16,
    tx: mpsc::Sender<TermEvent>,
) -> Result<SessionHandle, String> {
    unsafe {
        let master_fd = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC);
        if master_fd < 0 {
            return Err(format!(
                "could not allocate a pseudo-terminal: {}",
                std::io::Error::last_os_error()
            ));
        }
        if libc::grantpt(master_fd) != 0 || libc::unlockpt(master_fd) != 0 {
            let err = std::io::Error::last_os_error();
            libc::close(master_fd);
            return Err(format!("could not unlock pseudo-terminal: {err}"));
        }

        let mut name_buf = [0 as libc::c_char; 256];
        if libc::ptsname_r(master_fd, name_buf.as_mut_ptr(), name_buf.len()) != 0 {
            let err = std::io::Error::last_os_error();
            libc::close(master_fd);
            return Err(format!("could not resolve pseudo-terminal name: {err}"));
        }
        let slave_fd = libc::open(name_buf.as_ptr(), libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC);
        if slave_fd < 0 {
            let err = std::io::Error::last_os_error();
            libc::close(master_fd);
            return Err(format!("could not open pseudo-terminal slave: {err}"));
        }
        let size = libc::winsize {
            ws_row: rows,
            ws_col: cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        libc::ioctl(master_fd, libc::TIOCSWINSZ as _, &size);

        let slave_file = File::from_raw_fd(slave_fd);
        let stdin = match slave_file.try_clone() {
            Ok(f) => f,
            Err(e) => {
                libc::close(master_fd);
                return Err(format!("could not configure pseudo-terminal: {e}"));
            }
        };
        let stdout = match slave_file.try_clone() {
            Ok(f) => f,
            Err(e) => {
                libc::close(master_fd);
                return Err(format!("could not configure pseudo-terminal: {e}"));
            }
        };
        let stderr = match slave_file.try_clone() {
            Ok(f) => f,
            Err(e) => {
                libc::close(master_fd);
                return Err(format!("could not configure pseudo-terminal: {e}"));
            }
        };

        let mut cmd = Command::new("bash");
        cmd.arg("-c")
            .arg(command)
            .env("TERM", "xterm-256color")
            .env("COLORTERM", "truecolor")
            .env("COLUMNS", cols.to_string())
            .env("LINES", rows.to_string())
            .stdin(Stdio::from(stdin))
            .stdout(Stdio::from(stdout))
            .stderr(Stdio::from(stderr));
        cmd.pre_exec(|| {
            if libc::setsid() < 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
        let mut child = match cmd.spawn() {
            Ok(child) => child,
            Err(e) => {
                libc::close(master_fd);
                return Err(format!("could not start bash: {e}"));
            }
        };
        drop(slave_file);

        let pid = child.id() as libc::pid_t;
        let read_fd = libc::fcntl(master_fd, libc::F_DUPFD_CLOEXEC, 0);
        if read_fd < 0 {
            let err = std::io::Error::last_os_error();
            let _ = child.kill();
            let _ = child.wait();
            libc::close(master_fd);
            return Err(format!("could not duplicate pseudo-terminal: {err}"));
        }

        let tx_reader = tx.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                let n = libc::read(
                    read_fd,
                    buf.as_mut_ptr() as *mut libc::c_void,
                    buf.len(),
                );
                if n > 0 {
                    if tx_reader
                        .send(TermEvent::Output(buf[..n as usize].to_vec()))
                        .is_err()
                    {
                        break;
                    }
                } else if n == 0 {
                    break;
                } else if std::io::Error::last_os_error().kind()
                    != std::io::ErrorKind::Interrupted
                {
                    break;
                }
            }
            libc::close(read_fd);
            let _ = tx_reader.send(TermEvent::Eof);
        });

        let exited = Arc::new(AtomicBool::new(false));
        let exited_wait = Arc::clone(&exited);
        std::thread::spawn(move || {
            let info = match child.wait() {
                Ok(status) => ExitInfo {
                    code: status.code(),
                    signal: status.signal(),
                },
                Err(_) => ExitInfo {
                    code: None,
                    signal: None,
                },
            };
            exited_wait.store(true, Ordering::SeqCst);
            let _ = tx.send(TermEvent::Exited(info));
        });

        Ok(SessionHandle {
            master_fd,
            pid,
            exited,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TermStatusLevel {
    Idle,
    Running,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Ink {
    DefaultFg,
    DefaultBg,
    Idx(u8),
    Rgb(u8, u8, u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct StyleKey {
    fg: Ink,
    bg: Ink,
    bold: bool,
    italic: bool,
    underline: bool,
}

impl StyleKey {
    fn from_cell(cell: &vt100::Cell, cursor: bool) -> Self {
        let fg = ink_from_vt(cell.fgcolor(), false);
        let bg = ink_from_vt(cell.bgcolor(), true);
        let (mut fg, mut bg) = if cell.inverse() { (bg, fg) } else { (fg, bg) };
        if cursor {
            std::mem::swap(&mut fg, &mut bg);
        }
        StyleKey {
            fg,
            bg,
            bold: cell.bold(),
            italic: cell.italic(),
            underline: cell.underline(),
        }
    }
}

fn ink_from_vt(color: vt100::Color, background: bool) -> Ink {
    match color {
        vt100::Color::Default => {
            if background {
                Ink::DefaultBg
            } else {
                Ink::DefaultFg
            }
        }
        vt100::Color::Idx(i) => Ink::Idx(i),
        vt100::Color::Rgb(r, g, b) => Ink::Rgb(r, g, b),
    }
}

fn ink_hex(ink: Ink) -> String {
    match ink {
        Ink::DefaultFg => "#cdd6f4".to_string(),
        Ink::DefaultBg => "#1e1e2e".to_string(),
        Ink::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        Ink::Idx(i) => indexed_hex(i),
    }
}

fn indexed_hex(i: u8) -> String {
    const BASE: [&str; 16] = [
        "#45475a", "#f38ba8", "#a6e3a1", "#f9e2af", "#89b4fa", "#f5c2e7", "#94e2d5", "#bac2de",
        "#585b70", "#f38ba8", "#a6e3a1", "#f9e2af", "#89b4fa", "#f5c2e7", "#94e2d5", "#a6adc8",
    ];
    if i < 16 {
        return BASE[i as usize].to_string();
    }
    if i < 232 {
        let v = i - 16;
        let component = |x: u8| -> u8 {
            if x == 0 {
                0
            } else {
                55 + x * 40
            }
        };
        let r = component(v / 36);
        let g = component((v % 36) / 6);
        let b = component(v % 6);
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        let level = 8 + (i - 232) * 10;
        format!("#{level:02x}{level:02x}{level:02x}")
    }
}

struct TerminalCore {
    parser: vt100::Parser,
    cols: u16,
    rows: u16,
    session: Option<SessionHandle>,
    receiver: Option<mpsc::Receiver<TermEvent>>,
    running: bool,
    eof: bool,
    exit_info: Option<ExitInfo>,
    exit_seen_at: Option<Instant>,
    status: String,
    level: TermStatusLevel,
    dirty: bool,
    tags: HashMap<StyleKey, TextTag>,
}

impl TerminalCore {
    fn new(cols: u16, rows: u16) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        TerminalCore {
            parser: vt100::Parser::new(
                NonZeroU16::new(rows).unwrap(),
                NonZeroU16::new(cols).unwrap(),
                TERMINAL_SCROLLBACK,
            ),
            cols,
            rows,
            session: None,
            receiver: None,
            running: false,
            eof: false,
            exit_info: None,
            exit_seen_at: None,
            status: "Idle — press Run Script to start".to_string(),
            level: TermStatusLevel::Idle,
            dirty: true,
            tags: HashMap::new(),
        }
    }

    fn can_input(&self) -> bool {
        self.running
            && self
                .session
                .as_ref()
                .is_some_and(|session| session.master_fd >= 0)
    }

    fn start_script(&mut self, script: &ScriptInfo) {
        self.stop_current();
        let Some(command) = prepare_script_command(script) else {
            self.parser = vt100::Parser::new(
                NonZeroU16::new(self.rows.max(1)).unwrap(),
                NonZeroU16::new(self.cols.max(1)).unwrap(),
                TERMINAL_SCROLLBACK,
            );
            self.running = false;
            self.status = "Cannot run: script has no content".to_string();
            self.level = TermStatusLevel::Error;
            self.dirty = true;
            return;
        };

        self.parser = vt100::Parser::new(
            NonZeroU16::new(self.rows.max(1)).unwrap(),
            NonZeroU16::new(self.cols.max(1)).unwrap(),
            TERMINAL_SCROLLBACK,
        );
        self.eof = false;
        self.exit_info = None;
        self.exit_seen_at = None;
        let (tx, rx) = mpsc::channel();
        match spawn_pty(&command, self.cols, self.rows, tx) {
            Ok(session) => {
                self.session = Some(session);
                self.receiver = Some(rx);
                self.running = true;
                self.status = "Running…".to_string();
                self.level = TermStatusLevel::Running;
            }
            Err(e) => {
                self.running = false;
                self.parser.process(
                    format!("[lixvix] Failed to start terminal: {e}\r\n").as_bytes(),
                );
                self.status = format!("Failed to start: {e}");
                self.level = TermStatusLevel::Error;
            }
        }
        self.dirty = true;
    }

    fn stop_current(&mut self) {
        self.receiver = None;
        if let Some(mut session) = self.session.take() {
            session.force_kill();
        }
        self.running = false;
        self.eof = false;
        self.exit_info = None;
        self.exit_seen_at = None;
    }

    fn stop(&mut self) {
        if let Some(session) = self.session.as_mut() {
            session.terminate();
            self.status = "Stopping…".to_string();
            self.level = TermStatusLevel::Warning;
        }
    }

    fn dispose(&mut self) {
        self.stop_current();
    }

    fn send(&mut self, bytes: &[u8]) {
        if self.running
            && let Some(session) = self.session.as_mut()
        {
            session.write(bytes);
        }
    }

    fn set_size(&mut self, cols: u16, rows: u16) -> bool {
        let cols = cols.max(1);
        let rows = rows.max(1);
        if cols == self.cols && rows == self.rows {
            return false;
        }
        self.cols = cols;
        self.rows = rows;
        self.parser.set_size(
            NonZeroU16::new(rows).unwrap(),
            NonZeroU16::new(cols).unwrap(),
        );
        if let Some(session) = self.session.as_ref() {
            session.resize(cols, rows);
        }
        self.dirty = true;
        true
    }

    fn poll(&mut self) -> (bool, bool) {
        let mut events = Vec::new();
        let mut disconnected = false;
        if let Some(rx) = &self.receiver {
            loop {
                match rx.try_recv() {
                    Ok(event) => events.push(event),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        let mut output = false;
        for event in events {
            match event {
                TermEvent::Output(data) => {
                    self.parser.process(&data);
                    output = true;
                }
                TermEvent::Eof => {
                    self.eof = true;
                }
                TermEvent::Exited(info) => {
                    self.exit_info = Some(info);
                    self.exit_seen_at = Some(Instant::now());
                }
            }
        }
        if disconnected {
            self.eof = true;
        }

        let should_finish = self.exit_info.is_some()
            && (self.eof
                || self
                    .exit_seen_at
                    .is_some_and(|t| t.elapsed() > Duration::from_millis(120)));
        let mut state_changed = false;
        if should_finish {
            let info = self.exit_info.take().unwrap_or(ExitInfo {
                code: None,
                signal: None,
            });
            self.finish(info);
            state_changed = true;
            output = true;
        }

        let dirty = output || self.dirty;
        self.dirty = false;
        (dirty, state_changed)
    }

    fn finish(&mut self, info: ExitInfo) {
        self.running = false;
        self.receiver = None;
        self.eof = false;
        self.exit_info = None;
        self.exit_seen_at = None;
        if let Some(mut session) = self.session.take() {
            session.close_fd();
        }
        match (info.code, info.signal) {
            (Some(0), _) => {
                self.status = "Finished (exit 0)".to_string();
                self.level = TermStatusLevel::Success;
            }
            (Some(code), _) => {
                self.status = format!("Finished (exit {code})");
                self.level = TermStatusLevel::Error;
            }
            (_, Some(signal)) => {
                self.status = format!("Stopped (signal {signal})");
                self.level = TermStatusLevel::Warning;
            }
            _ => {
                self.status = "Finished".to_string();
                self.level = TermStatusLevel::Idle;
            }
        }
        self.dirty = true;
    }
}

#[derive(Clone)]
struct TerminalWidgets {
    scrolled: ScrolledWindow,
    text_view: TextView,
    status_label: Label,
    spinner: gtk::Spinner,
    stop_button: gtk::Button,
    entry: gtk::Entry,
    send_button: gtk::Button,
}

fn build_terminal_pane(
    core: Rc<RefCell<TerminalCore>>,
    destroyed: Rc<Cell<bool>>,
    close_target: gtk::ToggleButton,
) -> (GtkBox, TerminalWidgets) {
    let pane = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .css_classes(vec!["terminal-pane"])
        .build();

    let header = GtkBox::builder()
        .orientation(Orientation::Horizontal)
        .spacing(8)
        .margin_top(8)
        .margin_bottom(8)
        .margin_start(12)
        .margin_end(12)
        .css_classes(vec!["terminal-header"])
        .build();
    let icon = gtk::Image::builder()
        .icon_name("utilities-terminal-symbolic")
        .build();
    let spinner = gtk::Spinner::new();
    spinner.set_visible(false);
    let title = Label::builder()
        .label("Terminal")
        .css_classes(vec!["heading"])
        .build();
    let status_label = Label::builder()
        .label("Idle")
        .css_classes(vec!["caption", "dim-label"])
        .hexpand(true)
        .halign(gtk::Align::Start)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    let stop_button = gtk::Button::builder()
        .label("Stop")
        .css_classes(vec!["flat"])
        .tooltip_text("Stop the running script")
        .sensitive(false)
        .build();
    let close_button = gtk::Button::builder()
        .icon_name("window-close-symbolic")
        .css_classes(vec!["flat"])
        .tooltip_text("Hide the terminal pane")
        .build();
    {
        let close_target = close_target.clone();
        close_button.connect_clicked(move |_| close_target.set_active(false));
    }
    header.append(&icon);
    header.append(&title);
    header.append(&spinner);
    header.append(&status_label);
    header.append(&stop_button);
    header.append(&close_button);

    let text_view = TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .wrap_mode(gtk::WrapMode::None)
        .monospace(true)
        .can_focus(true)
        .focus_on_click(true)
        .hexpand(true)
        .vexpand(true)
        .css_classes(vec!["terminal-view"])
        .build();

    let scrolled = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Automatic)
        .vscrollbar_policy(PolicyType::Automatic)
        .hexpand(true)
        .vexpand(true)
        .build();
    scrolled.set_child(Some(&text_view));

    let input_row = GtkBox::builder()
        .orientation(Orientation::Horizontal)
        .spacing(6)
        .margin_top(6)
        .margin_bottom(10)
        .margin_start(10)
        .margin_end(10)
        .build();
    let entry = gtk::Entry::builder()
        .placeholder_text("Type input for prompts (y/n, choices) and press Enter…")
        .tooltip_text("Tip: click the terminal view to type directly; sudo passwords stay hidden there")
        .hexpand(true)
        .sensitive(false)
        .build();
    let send_button = gtk::Button::builder()
        .label("Send")
        .sensitive(false)
        .build();
    input_row.append(&entry);
    input_row.append(&send_button);

    pane.append(&header);
    pane.append(&scrolled);
    pane.append(&input_row);

    let widgets = TerminalWidgets {
        scrolled: scrolled.clone(),
        text_view: text_view.clone(),
        status_label: status_label.clone(),
        spinner: spinner.clone(),
        stop_button: stop_button.clone(),
        entry: entry.clone(),
        send_button: send_button.clone(),
    };

    // Keyboard input captured directly by the terminal view.
    {
        let core_keys = Rc::clone(&core);
        let key_controller = gtk::EventControllerKey::new();
        key_controller.set_propagation_phase(gtk::PropagationPhase::Capture);
        key_controller.connect_key_pressed(move |_, keyval, _, state| {
            let mut core = core_keys.borrow_mut();
            if !core.can_input() {
                return glib::Propagation::Proceed;
            }
            let app_cursor = core.parser.screen().application_cursor();
            match keyval_to_bytes(keyval, state, app_cursor) {
                Some(bytes) => {
                    core.send(&bytes);
                    glib::Propagation::Stop
                }
                None => glib::Propagation::Proceed,
            }
        });
        text_view.add_controller(key_controller);
    }

    // Input entry: convenient for line-based prompts such as sudo / y/n.
    {
        let send_entry = {
            let core = Rc::clone(&core);
            let entry = entry.clone();
            move || {
                let text = entry.text().to_string();
                if text.is_empty() {
                    return;
                }
                let mut bytes = text.into_bytes();
                bytes.push(b'\r');
                let mut core = core.borrow_mut();
                if core.can_input() {
                    core.send(&bytes);
                    entry.set_text("");
                }
            }
        };
        let send_activate = send_entry.clone();
        entry.connect_activate(move |_| send_activate());
        let send_click = send_entry.clone();
        send_button.connect_clicked(move |_| send_click());
    }

    // Stop / close controls.
    {
        let core = Rc::clone(&core);
        let widgets = widgets.clone();
        stop_button.clone().connect_clicked(move |_| {
            {
                let mut core = core.borrow_mut();
                core.stop();
            }
            let core = core.borrow();
            sync_terminal_widgets(&core, &widgets);
        });
    }

    {
        let core = core.borrow();
        sync_terminal_widgets(&core, &widgets);
    }

    // Poll terminal events and resize the PTY to the pane size.
    {
        let weak_core = Rc::downgrade(&core);
        let widgets = widgets.clone();
        let mut last_size = (0i32, 0i32);
        glib::timeout_add_local(Duration::from_millis(20), move || {
            if destroyed.get() {
                return glib::ControlFlow::Break;
            }
            let Some(core_rc) = weak_core.upgrade() else {
                return glib::ControlFlow::Break;
            };

            let mut resized = false;
            {
                let size = (widgets.scrolled.width(), widgets.scrolled.height());
                if size != last_size && size.0 > 100 && size.1 > 60 {
                    last_size = size;
                    let ctx = widgets.text_view.pango_context();
                    let layout = gtk::pango::Layout::new(&ctx);
                    layout.set_text("M");
                    let (char_w, char_h) = layout.pixel_size();
                    if char_w > 0 && char_h > 0 {
                        let cols = (((size.0 - 24) / char_w).clamp(20, 240)) as u16;
                        let rows = (((size.1 - 24) / char_h).clamp(5, 120)) as u16;
                        let mut core = core_rc.borrow_mut();
                        resized = core.set_size(cols, rows);
                    }
                }
            }
            let (dirty, state_changed) = {
                let mut core = core_rc.borrow_mut();
                let (poll_dirty, changed) = core.poll();
                (resized || poll_dirty || core.dirty, changed)
            };
            if state_changed {
                let core = core_rc.borrow();
                sync_terminal_widgets(&core, &widgets);
            }
            if dirty {
                let mut core = core_rc.borrow_mut();
                render_terminal(&mut core, &widgets.text_view);
            }
            glib::ControlFlow::Continue
        });
    }

    (pane, widgets)
}

fn start_terminal_script(
    core: &Rc<RefCell<TerminalCore>>,
    widgets: &TerminalWidgets,
    script: &ScriptInfo,
) {
    {
        let mut core = core.borrow_mut();
        core.start_script(script);
    }
    {
        let core = core.borrow();
        sync_terminal_widgets(&core, widgets);
    }
    let mut core = core.borrow_mut();
    render_terminal(&mut core, &widgets.text_view);
}

fn sync_terminal_widgets(core: &TerminalCore, widgets: &TerminalWidgets) {
    widgets.status_label.set_label(&core.status);
    for class in ["dim-label", "accent", "success", "warning", "error"] {
        widgets.status_label.remove_css_class(class);
    }
    match core.level {
        TermStatusLevel::Idle => widgets.status_label.add_css_class("dim-label"),
        TermStatusLevel::Running => widgets.status_label.add_css_class("accent"),
        TermStatusLevel::Success => widgets.status_label.add_css_class("success"),
        TermStatusLevel::Warning => widgets.status_label.add_css_class("warning"),
        TermStatusLevel::Error => widgets.status_label.add_css_class("error"),
    }
    if core.running {
        widgets.spinner.set_visible(true);
        widgets.spinner.start();
    } else {
        widgets.spinner.stop();
        widgets.spinner.set_visible(false);
    }
    let active = core.can_input();
    widgets.stop_button.set_sensitive(active);
    widgets.entry.set_sensitive(active);
    widgets.send_button.set_sensitive(active);
}

fn keyval_to_bytes(
    keyval: gtk::gdk::Key,
    state: gtk::gdk::ModifierType,
    app_cursor: bool,
) -> Option<Vec<u8>> {
    let ctrl = state.contains(gtk::gdk::ModifierType::CONTROL_MASK);
    let alt = state.contains(gtk::gdk::ModifierType::ALT_MASK);
    let shift = state.contains(gtk::gdk::ModifierType::SHIFT_MASK);

    let mut out = Vec::new();
    let seq: Option<&[u8]> = match keyval {
        gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter => Some(b"\r"),
        gtk::gdk::Key::BackSpace => Some(b"\x7f"),
        gtk::gdk::Key::Tab if shift => Some(b"\x1b[Z"),
        gtk::gdk::Key::ISO_Left_Tab => Some(b"\x1b[Z"),
        gtk::gdk::Key::Tab => Some(b"\t"),
        gtk::gdk::Key::Escape => Some(b"\x1b"),
        gtk::gdk::Key::Up => Some(if app_cursor { b"\x1bOA" } else { b"\x1b[A" }),
        gtk::gdk::Key::Down => Some(if app_cursor { b"\x1bOB" } else { b"\x1b[B" }),
        gtk::gdk::Key::Right => Some(if app_cursor { b"\x1bOC" } else { b"\x1b[C" }),
        gtk::gdk::Key::Left => Some(if app_cursor { b"\x1bOD" } else { b"\x1b[D" }),
        gtk::gdk::Key::Home => Some(if app_cursor { b"\x1bOH" } else { b"\x1b[H" }),
        gtk::gdk::Key::End => Some(if app_cursor { b"\x1bOF" } else { b"\x1b[F" }),
        gtk::gdk::Key::Page_Up => Some(b"\x1b[5~"),
        gtk::gdk::Key::Page_Down => Some(b"\x1b[6~"),
        gtk::gdk::Key::Delete => Some(b"\x1b[3~"),
        gtk::gdk::Key::Insert => Some(b"\x1b[2~"),
        gtk::gdk::Key::F1 => Some(b"\x1bOP"),
        gtk::gdk::Key::F2 => Some(b"\x1bOQ"),
        gtk::gdk::Key::F3 => Some(b"\x1bOR"),
        gtk::gdk::Key::F4 => Some(b"\x1bOS"),
        _ => None,
    };
    if let Some(seq) = seq {
        if alt {
            out.push(0x1b);
        }
        out.extend_from_slice(seq);
        return Some(out);
    }

    if let Some(ch) = keyval.to_unicode() {
        if ctrl {
            if ch.is_ascii() {
                let byte = (ch.to_ascii_lowercase() as u8) & 0x1f;
                if byte != 0 {
                    if alt {
                        out.push(0x1b);
                    }
                    out.push(byte);
                    return Some(out);
                }
            }
            return None;
        }
        if alt {
            out.push(0x1b);
        }
        let mut buf = [0u8; 4];
        out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
        return Some(out);
    }
    None
}

fn get_terminal_tag(
    key: StyleKey,
    buffer: &TextBuffer,
    tags: &mut HashMap<StyleKey, TextTag>,
) -> TextTag {
    if let Some(tag) = tags.get(&key) {
        return tag.clone();
    }
    let fg = ink_hex(key.fg);
    let bg = ink_hex(key.bg);
    let mut builder = TextTag::builder()
        .foreground(fg.as_str())
        .background(bg.as_str());
    if key.bold {
        builder = builder.weight(700);
    }
    if key.italic {
        builder = builder.style(gtk::pango::Style::Italic);
    }
    if key.underline {
        builder = builder.underline(gtk::pango::Underline::Single);
    }
    let tag = builder.build();
    buffer.tag_table().add(&tag);
    tags.insert(key, tag.clone());
    tag
}

fn write_terminal_row(
    screen: &vt100::Screen,
    row: u16,
    cols: u16,
    cursor: Option<(u16, u16)>,
    buffer: &TextBuffer,
    end: &mut gtk::TextIter,
    tags: &mut HashMap<StyleKey, TextTag>,
) {
    let mut last_col = 0usize;
    for col in 0..cols {
        if let Some(cell) = screen.cell(row, col)
            && (cell.has_contents()
                || cell.inverse()
                || cell.underline()
                || !matches!(cell.fgcolor(), vt100::Color::Default)
                || !matches!(cell.bgcolor(), vt100::Color::Default))
        {
            last_col = col as usize + 1;
        }
    }
    if let Some((cursor_row, cursor_col)) = cursor
        && cursor_row == row
    {
        last_col = last_col.max(cursor_col as usize + 1);
    }
    let end_col = last_col.min(cols as usize);
    if end_col == 0 {
        return;
    }

    let mut current_style: Option<StyleKey> = None;
    let mut run = String::new();
    let mut flush = |style: StyleKey, run: &mut String| {
        if run.is_empty() {
            return;
        }
        let tag = get_terminal_tag(style, buffer, tags);
        buffer.insert_with_tags(end, run, &[&tag]);
        run.clear();
    };

    for col in 0..end_col as u16 {
        let Some(cell) = screen.cell(row, col) else {
            break;
        };
        if cell.is_wide_continuation() {
            continue;
        }
        let is_cursor = cursor == Some((row, col));
        let style = StyleKey::from_cell(cell, is_cursor);
        if current_style != Some(style) {
            if let Some(prev) = current_style {
                flush(prev, &mut run);
            }
            current_style = Some(style);
        }
        if is_cursor && !cell.has_contents() {
            run.push(' ');
        } else if cell.has_contents() {
            if cell.contents().is_empty() {
                run.push(' ');
            } else {
                run.push_str(cell.contents());
            }
        } else {
            run.push(' ');
        }
    }
    if let Some(style) = current_style {
        flush(style, &mut run);
    }
}

fn render_terminal(core: &mut TerminalCore, text_view: &TextView) {
    let buffer = text_view.buffer();
    buffer.set_text("");
    let mut end = buffer.end_iter();
    let cols = core.cols;
    let rows = core.rows;
    let running = core.running;
    let TerminalCore {
        parser, tags, ..
    } = core;

    let alternate = parser.screen().alternate_screen();
    let scrollback_len = if alternate {
        0
    } else {
        parser.screen().scrollback_len()
    };
    let start = scrollback_len.saturating_sub(TERMINAL_RENDER_SCROLLBACK);
    for idx in start..scrollback_len {
        let offset = scrollback_len - idx;
        parser.screen_mut().set_scrollback(offset);
        write_terminal_row(
            parser.screen(),
            0,
            cols,
            None,
            &buffer,
            &mut end,
            tags,
        );
        buffer.insert(&mut end, "\n");
    }
    parser.screen_mut().set_scrollback(0);
    let screen = parser.screen();
    let cursor = if running && !screen.hide_cursor() {
        Some(screen.cursor_position())
    } else {
        None
    };
    for row in 0..rows {
        write_terminal_row(screen, row, cols, cursor, &buffer, &mut end, tags);
        if row + 1 < rows {
            buffer.insert(&mut end, "\n");
        }
    }
    if let Some(adj) = text_view.vadjustment() {
        adj.set_value((adj.upper() - adj.page_size()).max(0.0));
    }
}

fn prepare_script_command(script: &ScriptInfo) -> Option<String> {
    if script.content.is_empty() {
        return None;
    }
    let name_slug = slugify(&script.name);
    let path = cache_dir().join("scripts").join(format!("{name_slug}.sh"));
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::write(&path, &script.content).is_err() {
        return None;
    }
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).ok();

    mark_recent(&script.name);

    let command = if script.use_sudo {
        format!("exec sudo bash {}", sh_quote(&path.to_string_lossy()))
    } else {
        format!("exec bash {}", sh_quote(&path.to_string_lossy()))
    };
    Some(command)
}

fn refresh_scripts(
    flow: &FlowBox,
    state: &AutoscriptState,
    load_more: &gtk::Button,
    status: &Label,
) {
    let result: std::sync::Arc<std::sync::Mutex<Option<ScriptResult>>> =
        std::sync::Arc::new(std::sync::Mutex::new(None));
    let worker_result = std::sync::Arc::clone(&result);
    let (done_tx, done_rx) = std::sync::mpsc::channel::<()>();

    let flow = flow.clone();
    let state = state.clone();
    let load_more = load_more.clone();
    let status = status.clone();

    std::thread::spawn(move || {
        *worker_result.lock().unwrap() = Some(fetch_scripts());
        let _ = done_tx.send(());
    });

    glib::idle_add_local(move || {
        let finished = matches!(
            done_rx.try_recv(),
            Ok(()) | Err(std::sync::mpsc::TryRecvError::Disconnected)
        );
        if !finished {
            return glib::ControlFlow::Continue;
        }

        match result.lock().unwrap().take() {
            Some(Ok(scripts)) => {
                *state.store.borrow_mut() = scripts.clone();
                save_cached_scripts(&scripts);
                rebuild_tag_model(&state);
                apply_filters_and_render(&flow, &state, &load_more, &status);
            }
            Some(Err(e)) => {
                status.set_label(&format!("Failed to load scripts: {e}"));
                status.remove_css_class("dim-label");
                status.add_css_class("error");
            }
            None => {
                status.set_label("Script refresh returned no data.");
                status.remove_css_class("dim-label");
                status.add_css_class("error");
            }
        }
        glib::ControlFlow::Break
    });
}

fn render_cards(
    flow: &FlowBox,
    scripts: &[ScriptInfo],
    rendered: &Rc<Cell<usize>>,
    load_more: &gtk::Button,
    nav: &adw::NavigationView,
) {
    while let Some(child) = flow.first_child() {
        flow.remove(&child);
    }

    let n = scripts.len().min(PAGE_SIZE);
    rendered.set(n);
    for script in &scripts[..n] {
        flow.append(&script_card(script, nav));
    }

    load_more.set_visible(n < scripts.len());
}

fn append_more_scripts(
    flow: &FlowBox,
    state: &AutoscriptState,
    rendered: &Rc<Cell<usize>>,
) -> bool {
    let scripts = state.filtered.borrow();
    let start = rendered.get();
    if start >= scripts.len() {
        return false;
    }
    let end = (start + PAGE_SIZE).min(scripts.len());
    rendered.set(end);
    for script in &scripts[start..end] {
        flow.append(&script_card(script, &state.nav));
    }
    end < scripts.len()
}

fn update_status(
    status: &Label,
    filtered: &Rc<std::cell::RefCell<Vec<ScriptInfo>>>,
    rendered: &Rc<Cell<usize>>,
) {
    let total = filtered.borrow().len();
    let shown = rendered.get();
    let message = if total == 0 {
        "No scripts match the current search and filters.".to_string()
    } else if shown < total {
        format!("Showing {shown} of {total} scripts.")
    } else if total == 1 {
        "1 script — select it for details.".to_string()
    } else {
        format!("{total} scripts — select one for details.")
    };
    status.set_label(&message);
    status.remove_css_class("error");
    status.add_css_class("dim-label");
}

fn apply_filters(
    scripts: &[ScriptInfo],
    query: &str,
    sudo_idx: u32,
    tag: Option<&str>,
) -> Vec<ScriptInfo> {
    let q = query.trim().to_lowercase();
    scripts
        .iter()
        .filter(|s| match sudo_idx {
            1 => s.use_sudo,
            2 => !s.use_sudo,
            _ => true,
        })
        .filter(|s| {
            tag.is_none_or(|t| s.tags.split(',').any(|x| x.trim().eq_ignore_ascii_case(t)))
        })
        .filter(|s| {
            q.is_empty()
                || s.name.to_lowercase().contains(&q)
                || s.description.to_lowercase().contains(&q)
                || s.tags.to_lowercase().contains(&q)
                || s.usage.to_lowercase().contains(&q)
                || s.author.to_lowercase().contains(&q)
        })
        .cloned()
        .collect()
}

fn apply_filters_and_render(
    flow: &FlowBox,
    state: &AutoscriptState,
    load_more: &gtk::Button,
    status: &Label,
) {
    let scripts = apply_filters(
        &state.store.borrow(),
        &state.query.borrow(),
        state.sudo_idx.get(),
        state.tag_filter.borrow().as_deref(),
    );
    let has_filter = !state.query.borrow().trim().is_empty()
        || state.sudo_idx.get() != 0
        || state.tag_filter.borrow().is_some();
    *state.filtered.borrow_mut() = scripts;
    render_cards(
        flow,
        &state.filtered.borrow(),
        &state.rendered,
        load_more,
        &state.nav,
    );
    if state.filtered.borrow().is_empty() {
        if state.store.borrow().is_empty() {
            state.empty_state.set_title("No scripts available yet");
            state
                .empty_state
                .set_description(Some("Scripts load from GitHub automatically. Check your connection and try again."));
        } else {
            state.empty_state.set_title("No matching scripts");
            state
                .empty_state
                .set_description(Some("Try a different search term or clear the filters."));
        }
        state.empty_clear.set_visible(has_filter);
        state.content_stack.set_visible_child_name("empty");
    } else {
        state.content_stack.set_visible_child_name("cards");
    }
    update_status(status, &state.filtered, &state.rendered);
}

fn rebuild_tag_model(state: &AutoscriptState) {
    let scripts = state.store.borrow();
    let mut real: Vec<String> = Vec::new();
    let mut seen = HashSet::new();
    for s in scripts.iter() {
        for t in s.tags.split(',') {
            let t = t.trim();
            if t.is_empty() {
                continue;
            }
            if seen.insert(t.to_lowercase()) {
                real.push(t.to_string());
            }
        }
    }
    real.sort_by_key(|t| t.to_lowercase());

    let mut items: Vec<String> = Vec::with_capacity(real.len() + 1);
    items.push("All tags".to_string());
    items.extend(real);

    let strs: Vec<&str> = items.iter().map(String::as_str).collect();
    let model = StringList::new(&strs);
    state.tags_dd.set_model(Some(&model));
    *state.tags_items.borrow_mut() = items.clone();

    let selected = match state.tag_filter.borrow().as_deref() {
        None => 0,
        Some(f) => items.iter().position(|i| i == f).unwrap_or(0) as u32,
    };
    state.tags_dd.set_selected(selected);
}

fn script_card(script: &ScriptInfo, nav: &adw::NavigationView) -> gtk::Button {
    let content = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(6)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(14)
        .margin_end(14)
        .hexpand(true)
        .build();

    let title_row = GtkBox::builder()
        .orientation(Orientation::Horizontal)
        .spacing(8)
        .build();
    let title = Label::builder()
        .label(&script.name)
        .css_classes(vec!["heading"])
        .halign(gtk::Align::Start)
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    title_row.append(&title);
    if script.use_sudo {
        let badge = chip_label("sudo");
        badge.set_tooltip_text(Some("Requires sudo to run"));
        title_row.append(&badge);
    }

    let description_text = if script.description.trim().is_empty() {
        "No description provided."
    } else {
        script.description.as_str()
    };
    let description = Label::builder()
        .label(description_text)
        .css_classes(vec!["dim-label"])
        .halign(gtk::Align::Start)
        .xalign(0.0)
        .hexpand(true)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .lines(2)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();

    let footer = GtkBox::builder()
        .orientation(Orientation::Horizontal)
        .spacing(8)
        .margin_top(2)
        .build();
    let tags_text = script
        .tags
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    let footer_text = if tags_text.is_empty() {
        "View details".to_string()
    } else {
        tags_text
    };
    let tags = Label::builder()
        .label(&footer_text)
        .css_classes(vec!["caption", "dim-label"])
        .halign(gtk::Align::Start)
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    let arrow = gtk::Image::from_icon_name("go-next-symbolic");
    arrow.set_pixel_size(14);
    arrow.set_opacity(0.5);
    footer.append(&tags);
    footer.append(&arrow);

    content.append(&title_row);
    content.append(&description);
    content.append(&footer);

    let button = gtk::Button::builder()
        .css_classes(vec!["card", "script-card"])
        .hexpand(true)
        .height_request(116)
        .tooltip_text(format!("View details for {}", script.name))
        .build();
    button.set_child(Some(&content));
    let script = script.clone();
    let nav = nav.clone();
    button.connect_clicked(move |_| push_script_detail(&nav, &script));
    button
}

fn fill_list(
    list: &ListBox,
    scripts: &[ScriptInfo],
    nav: &adw::NavigationView,
    rendered: &Rc<Cell<usize>>,
    load_more: &adw::ActionRow,
    empty_title: &str,
    empty_subtitle: &str,
) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    if scripts.is_empty() {
        let empty = adw::ActionRow::builder()
            .title(empty_title)
            .subtitle(empty_subtitle)
            .build();
        empty.set_activatable(false);
        list.append(&empty);
        rendered.set(0);
        load_more.set_visible(false);
        return;
    }

    let n = scripts.len().min(PAGE_SIZE);
    rendered.set(n);
    for script in &scripts[..n] {
        append_list_row(list, script, nav);
    }

    if n < scripts.len() {
        load_more.set_title(&format!("Show {} more…", (scripts.len() - n).min(PAGE_SIZE)));
        load_more.set_visible(true);
        list.append(load_more);
    } else {
        load_more.set_visible(false);
    }
}

fn append_list_row(list: &ListBox, script: &ScriptInfo, nav: &adw::NavigationView) {
    let subtitle = if script.use_sudo && !script.description.is_empty() {
        format!("Requires sudo · {}", script.description)
    } else if script.use_sudo {
        "Requires sudo".to_string()
    } else {
        script.description.clone()
    };
    let row = adw::ActionRow::builder()
        .title(&script.name)
        .subtitle(&subtitle)
        .build();
    row.set_activatable(true);
    let icon = gtk::Image::from_icon_name("utilities-terminal-symbolic");
    icon.set_pixel_size(16);
    icon.add_css_class("dim-label");
    row.add_prefix(&icon);
    let arrow = gtk::Image::from_icon_name("go-next-symbolic");
    arrow.set_pixel_size(14);
    arrow.set_opacity(0.4);
    row.add_suffix(&arrow);
    let script = script.clone();
    let nav = nav.clone();
    row.connect_activated(move |_| push_script_detail(&nav, &script));
    list.append(&row);
}

fn append_list_more(
    list: &ListBox,
    store: &Rc<std::cell::RefCell<Vec<ScriptInfo>>>,
    nav: &adw::NavigationView,
    rendered: &Rc<Cell<usize>>,
    load_more: &adw::ActionRow,
) {
    let scripts = store.borrow();
    let start = rendered.get();
    let end = (start + PAGE_SIZE).min(scripts.len());
    rendered.set(end);
    for script in &scripts[start..end] {
        append_list_row(list, script, nav);
    }
    if end < scripts.len() {
        load_more.set_title(&format!("Show {} more…", (scripts.len() - end).min(PAGE_SIZE)));
        load_more.set_visible(true);
        list.remove(load_more);
        list.append(load_more);
    } else {
        load_more.set_visible(false);
    }
}

fn fetch_scripts() -> ScriptResult {
    if gh_available() {
        match fetch_scripts_via_gh() {
            Ok(scripts) if !scripts.is_empty() => return Ok(scripts),
            Ok(_) => {}
            Err(e) => eprintln!("[lixvix] gh fetch failed, falling back to HTTP: {e}"),
        }
    }
    fetch_scripts_via_http()
}

fn gh_available() -> bool {
    std::process::Command::new("gh")
        .arg("auth")
        .arg("status")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn gh(args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("gh")
        .args(args)
        .output()
        .ok()?;
    if out.status.success() {
        String::from_utf8(out.stdout).ok()
    } else {
        None
    }
}

fn fetch_scripts_via_gh() -> ScriptResult {
    let list_args = [
        "api",
        &format!(
            "repos/{AUTO_SCRIPTS_REPO}/contents/{AUTO_SCRIPTS_DIR}"
        ),
        "--jq",
        ".[] | select(.name | endswith(\".sh\")) | {name, download_url}",
    ];
    let listing = gh(&list_args).ok_or_else(|| "gh failed to list scripts".to_string())?;

    let mut scripts = Vec::new();
    for line in listing.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let entry: GitDirEntry = serde_json::from_str(line)
            .map_err(|e| format!("unable to parse gh output: {e}"))?;

        let raw_args = ["api", &entry.download_url];
        if let Some(content) = gh(&raw_args) {
            scripts.push(parse_script(&entry.name, &entry.download_url, &content));
        }
    }

    if scripts.is_empty() {
        return Err("no .sh scripts found in the repo folder".to_string());
    }

    scripts.sort_by_key(|s| s.name.to_lowercase());
    Ok(scripts)
}

fn fetch_scripts_via_http() -> ScriptResult {
    let client = reqwest::blocking::Client::builder()
        .user_agent(format!("LixVix/0.1 (+https://github.com/{AUTO_SCRIPTS_REPO})"))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;

    let api_url = format!(
        "https://api.github.com/repos/{AUTO_SCRIPTS_REPO}/contents/{AUTO_SCRIPTS_DIR}"
    );

    let entries: Vec<GitDirEntry> = client
        .get(&api_url)
        .send()
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .map_err(|e| e.to_string())?;

    let mut scripts = Vec::new();
    for entry in entries {
        if !entry.name.ends_with(".sh") {
            continue;
        }
        let Ok(resp) = client.get(&entry.download_url).send() else {
            continue;
        };
        if resp.status().is_success()
            && let Ok(text) = resp.text()
        {
            scripts.push(parse_script(&entry.name, &entry.download_url, &text));
        }
    }

    scripts.sort_by_key(|s| s.name.to_lowercase());
    Ok(scripts)
}

fn parse_script(file_name: &str, url: &str, content: &str) -> ScriptInfo {
    const LABELS: [&str; 7] = [
        "name",
        "version",
        "author",
        "tags",
        "description",
        "usage",
        "sudo",
    ];

    let mut info = ScriptInfo {
        name: file_name.to_string(),
        description: String::new(),
        usage: String::new(),
        tags: String::new(),
        url: url.to_string(),
        version: String::new(),
        author: String::new(),
        use_sudo: false,
        content: content.to_string(),
    };

    let mut desc: Vec<String> = Vec::new();
    let mut usage: Vec<String> = Vec::new();
    let mut in_usage = false;

    for raw in content.lines() {
        let trimmed = raw.trim();
        if trimmed.starts_with("#!") {
            continue;
        }
        if !trimmed.starts_with('#') {
            break;
        }
        let line = trimmed.trim_start_matches('#').trim().to_string();
        if line.is_empty() {
            continue;
        }

        let (key, value) = match line.split_once(':') {
            Some((k, v)) => {
                let key = k.trim().replace(' ', "").to_lowercase();
                if LABELS.contains(&key.as_str()) {
                    (Some(key), v.trim().to_string())
                } else {
                    (None, line)
                }
            }
            None => (None, line),
        };

        match key.as_deref() {
            Some("name") => info.name = value,
            Some("tags") => info.tags = value,
            Some("sudo") => {
                info.use_sudo =
                    matches!(value.to_lowercase().as_str(), "true" | "yes" | "1" | "required")
            }
            Some("description") => {
                in_usage = false;
                if !value.is_empty() {
                    desc.push(value);
                }
            }
            Some("usage") => {
                in_usage = true;
                if !value.is_empty() {
                    usage.push(value);
                }
            }
            Some("version") => info.version = value,
            Some("author") => info.author = value,
            _ => {
                if in_usage {
                    if !value.is_empty() {
                        usage.push(value);
                    }
                } else {
                    desc.push(value);
                }
            }
        }
    }

    if !info.use_sudo && usage.join("\n").contains("sudo") {
        info.use_sudo = true;
    }

    info.description = desc.join("\n");
    info.usage = usage.join("\n");

    if info.name == file_name
        && let Some(first) = desc.first()
    {
        let candidate = first.trim().trim_end_matches(".sh");
        info.name = candidate.to_string();
    }

    info
}

// --- local persistence -----------------------------------------------------

fn cache_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".cache/lixvix")
}

fn config_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".config/lixvix")
}

fn scripts_cache_path() -> PathBuf {
    cache_dir().join("autoscripts.json")
}

fn bookmarks_path() -> PathBuf {
    config_dir().join("bookmarks.json")
}

fn recent_path() -> PathBuf {
    cache_dir().join("recent.json")
}

fn load_cached_scripts() -> Vec<ScriptInfo> {
    std::fs::read_to_string(scripts_cache_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<ScriptInfo>>(&raw).ok())
        .unwrap_or_default()
}

fn save_cached_scripts(scripts: &[ScriptInfo]) {
    save_json(scripts_cache_path(), &serde_json::to_string(scripts).unwrap_or_default());
}

fn load_bookmarks() -> Vec<String> {
    std::fs::read_to_string(bookmarks_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .unwrap_or_default()
}

fn toggle_bookmark(name: &str) -> bool {
    let mut bookmarks = load_bookmarks();
    let present = bookmarks.iter().any(|b| b == name);
    if present {
        bookmarks.retain(|b| b != name);
    } else {
        bookmarks.push(name.to_string());
    }
    bookmarks.sort();
    save_json(bookmarks_path(), &serde_json::to_string(&bookmarks).unwrap_or_default());
    !present
}

fn load_bookmarked_scripts() -> Vec<ScriptInfo> {
    let scripts = load_cached_scripts();
    load_bookmarks()
        .iter()
        .filter_map(|name| find_script(&scripts, name))
        .cloned()
        .collect()
}

fn load_recent() -> Vec<(String, u64)> {
    std::fs::read_to_string(recent_path())
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<(String, u64)>>(&raw).ok())
        .unwrap_or_default()
}

fn load_recent_scripts() -> Vec<ScriptInfo> {
    let scripts = load_cached_scripts();
    load_recent()
        .iter()
        .filter_map(|(name, _)| find_script(&scripts, name))
        .cloned()
        .collect()
}

fn mark_recent(name: &str) {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut recents: Vec<(String, u64)> = load_recent();
    recents.retain(|(n, _)| n != name);
    recents.insert(0, (name.to_string(), now));
    recents.truncate(25);
    save_json(recent_path(), &serde_json::to_string(&recents).unwrap_or_default());
}

fn find_script<'a>(scripts: &'a [ScriptInfo], name: &str) -> Option<&'a ScriptInfo> {
    scripts.iter().find(|s| s.name == name)
}

fn save_json(path: PathBuf, data: &str) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, data);
}

fn slugify(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

fn sh_quote(s: &str) -> String {
    format!("'{s}'")
}

const SCRIPT_TEMPLATE: &str = r#"#!/usr/bin/env bash
#
# The block right after the shebang is the script's "catalog card".
# LixVix parses these #-prefixed lines and shows them in the AutoScripts tab.
#
# Name: My First Auto Script
# Version: 1.0.0
# Author: Your Name Here
# Tags: system, cleanup, demo
# Sudo: true
# Description: One-line summary of what the script does.
# Extra description lines can follow, still prefixed with '# ', and they
# are appended under the Description. Lists also work:
#   - Requires: curl
#   - Safe to run repeatedly (idempotent)
#
# Usage: ./my-first-auto-script.sh [options]
#   -h, --help      Show this help and exit.
#   -v, --version   Print the version and exit.
#
# Anything after the Usage section is not part of the header."#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_labeled_header() {
        let content = r#"#!/usr/bin/env bash
# Name: Fix Codec H.264
# Version: 2.1.0
# Author: Alice
# Tags: codec, multimedia
# Sudo: true
# Description: Installs multimedia codecs and FFmpeg.
#   Works on Debian, Fedora and Arch.
# Usage: ./fix-codec.sh
set -e
"#;
        let info = parse_script("fix-codec.sh", "https://x", content);
        assert_eq!(info.name, "Fix Codec H.264");
        assert_eq!(info.tags, "codec, multimedia");
        assert_eq!(info.version, "2.1.0");
        assert_eq!(info.author, "Alice");
        assert!(info.use_sudo);
        assert_eq!(
            info.description,
            "Installs multimedia codecs and FFmpeg.\nWorks on Debian, Fedora and Arch."
        );
        assert_eq!(info.usage, "./fix-codec.sh");
    }

    #[test]
    fn falls_back_to_freeform_comments() {
        let content = r#"#!/usr/bin/env bash
#
# install_codecs.sh
# Fully Written By LLM
# Install common multimedia codecs and FFmpeg support for:
#   - Ubuntu / Debian / Linux Mint
#   - Fedora / RHEL
#   - Arch Linux / Manjaro
#
# Usage:
#   sudo ./install_codecs.sh
#

set -e
"#;
        let info = parse_script("fix-codecH.264.sh", "https://x", content);
        assert_eq!(info.name, "install_codecs");
        assert!(info.description.contains("install_codecs.sh"));
        assert!(info.description.contains("Ubuntu / Debian"));
        assert!(info.usage.contains("sudo ./install_codecs.sh"));
        assert!(info.use_sudo, "sudo in usage should imply use_sudo");
    }

    #[test]
    fn applies_basic_filters() {
        let mk = |name: &str, sudo: bool, tags: &str, desc: &str| ScriptInfo {
            name: name.to_string(),
            description: desc.to_string(),
            usage: format!("bash {name}"),
            tags: tags.to_string(),
            url: format!("https://x/{name}"),
            version: "1.0.0".to_string(),
            author: "A".to_string(),
            use_sudo: sudo,
            content: String::new(),
        };
        let scripts = vec![
            mk("fix-codec.sh", true, "codec, multimedia", "Install codecs and FFmpeg"),
            mk("cleanup.sh", false, "system, cleanup", "Remove junk files"),
            mk("backup.sh", true, "system, backup", "Back up home folder"),
        ];

        let all = apply_filters(&scripts, "", 0, None);
        assert_eq!(all.len(), 3);

        let sudo_only = apply_filters(&scripts, "", 1, None);
        assert_eq!(sudo_only.len(), 2);

        let no_sudo = apply_filters(&scripts, "", 2, None);
        assert_eq!(no_sudo.len(), 1);
        assert_eq!(no_sudo[0].name, "cleanup.sh");

        let by_tag = apply_filters(&scripts, "", 0, Some("codec"));
        assert_eq!(by_tag.len(), 1);
        assert_eq!(by_tag[0].name, "fix-codec.sh");

        let by_text = apply_filters(&scripts, "backup", 0, None);
        assert_eq!(by_text.len(), 1);
        assert_eq!(by_text[0].name, "backup.sh");

        let combined = apply_filters(&scripts, "system", 1, Some("backup"));
        assert_eq!(combined.len(), 1);
        assert_eq!(combined[0].name, "backup.sh");
    }

    fn temp_home(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lixvix-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        unsafe { std::env::set_var("HOME", &dir) };
        dir
    }

    #[test]
    fn pty_interactively_reads_input() {
        let (tx, rx) = mpsc::channel();
        let mut session = spawn_pty(
            "printf 'Enter: '; IFS= read -r answer; printf '\\nGOT:%s\\n' \"$answer\"",
            80,
            24,
            tx,
        )
        .expect("spawn pty");
        session.write(b"hello\r");

        let mut output = Vec::new();
        let mut exited = false;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && !exited {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(TermEvent::Output(data)) => output.extend_from_slice(&data),
                Ok(TermEvent::Exited(info)) => {
                    assert_eq!(info.code, Some(0));
                    exited = true;
                }
                Ok(TermEvent::Eof) | Err(_) => {}
            }
        }
        assert!(exited, "pty child did not exit in time");
        let text = String::from_utf8_lossy(&output);
        assert!(text.contains("GOT:hello"), "unexpected pty output: {text:?}");
    }

    #[test]
    fn bookmarks_and_recent_persist() {
        let home = temp_home("bookmarks");
        assert!(toggle_bookmark("a.sh"));
        assert!(load_bookmarks().contains(&"a.sh".to_string()));
        assert!(!toggle_bookmark("a.sh"));
        assert!(load_bookmarks().is_empty());

        mark_recent("a.sh");
        mark_recent("b.sh");
        mark_recent("a.sh");
        let recents = load_recent();
        assert_eq!(recents.len(), 2);
        assert_eq!(recents[0].0, "a.sh");
        let _ = std::fs::remove_dir_all(home);
    }
}